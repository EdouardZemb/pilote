//! Le pointeur : `clic` et `molette` (ADR-0005, « Les gestes et l'ordre des gardes »).
//!
//! L'ordre : l'analyse et le journal, que `gestes` juge avant ; les positions 3 à 10 des gestes du
//! clavier (`preparer_le_geste`) ; la position 11, les touches de modification relues ; la
//! sensibilité de `pilote` au DPI de chaque écran (3), sans laquelle la zone cliente et la fenêtre
//! sous le point se liraient en pixels virtualisés quand `SendInput` vise des pixels physiques ;
//! les boutons inversés, lus une fois. Puis, pour chaque unité (un clic, un double clic ou un
//! cran), sa garde (`garder_l_unite`), dont les lectures d'entre-deux sont la zone cliente, relue
//! (3 si elle ne se lit pas), le bureau virtuel, le point d'écran calculé et jugé (dans la zone,
//! dans le bureau virtuel, sous une fenêtre acceptée comme le premier plan : 1), et le niveau du
//! processus de la fenêtre sous le point ; puis une seule relecture du premier plan ; puis ce même
//! point normalisé, le lot bâti sur lui, l'envoi par `Suivi::envoyer`, qui compte comme un geste,
//! et la cadence. Aucun lot ne se calcule d'avance : chaque unité vise le point qu'elle vient de
//! juger. Le pointeur n'est pas remis en place.

use crate::domaine::bureau::Bureau;
use crate::domaine::bureau::Evenement;
use crate::domaine::bureau::Point;
use crate::domaine::bureau::Rect;
use crate::domaine::cli::Cible;
use crate::domaine::fenetre::IdFenetre;
use crate::domaine::fenetre::PremierPlan;
use crate::domaine::fenetre::Retenue;
use crate::domaine::fenetre::accepte;
use crate::domaine::gestes::Avant;
use crate::domaine::gestes::CADENCE;
use crate::domaine::gestes::CHANGE;
use crate::domaine::gestes::Garde;
use crate::domaine::gestes::Suivi;
use crate::domaine::gestes::exiger_les_modificateurs_relaches;
use crate::domaine::gestes::garder_l_unite;
use crate::domaine::gestes::insertion_complete;
use crate::domaine::gestes::preparer_le_geste;
use crate::domaine::processus::Processus;
use crate::domaine::sortie::Arret;
use crate::domaine::sortie::Issue;
use crate::domaine::sortie::echec;
use crate::domaine::touches::CRAN;

/// Ce que fait le pointeur : un clic, double ou du bouton droit ; ou des crans de molette,
/// positifs vers le haut.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Clic { double: bool, droit: bool },
    Molette(i32),
}

/// Un geste du pointeur, tel que l'analyse le rend : le point en pixels physiques depuis le coin
/// haut gauche de la zone cliente de W.
#[derive(Clone, Debug, PartialEq)]
pub struct Pointage {
    pub cible: Cible,
    pub x: i32,
    pub y: i32,
    pub action: Action,
}

/// Le point d'écran `p`, en coordonnées normalisées du bureau virtuel, au quart de pixel, calculé
/// en `i64` (ADR-0005, « Les gestes et l'ordre des gardes ») : sur chaque axe, `min(65535, (4 ×
/// (p − origine) + 1) × 65536 / (4 × étendue))`. Dès 8 192 px d'écart à l'origine, le produit
/// dépasse `i32`, et un calcul qui déborderait en silence enverrait le clic ailleurs que le point
/// jugé.
pub fn normaliser(p: Point, virtuel: Rect) -> (u16, u16) {
    (
        sur_l_axe(p.x, virtuel.x, virtuel.largeur),
        sur_l_axe(p.y, virtuel.y, virtuel.hauteur),
    )
}

/// La coordonnée normalisée de `p` sur un axe d'`origine` et d'`etendue`, bornée à 0 et 65 535.
fn sur_l_axe(p: i32, origine: i32, etendue: u32) -> u16 {
    let etendue = i64::from(etendue).max(1);
    let n = (4 * (i64::from(p) - i64::from(origine)) + 1) * 65_536 / (4 * etendue);
    u16::try_from(n.clamp(0, 65_535)).unwrap_or(u16::MAX)
}

/// Le lot d'une unité, au point normalisé (`x`, `y`) : le déplacement absolu, puis un clic (le
/// bouton enfoncé, relâché), un double clic (deux fois) ou un cran (la molette de ±120, positive
/// vers le haut) ; `inverses` échange les boutons, que `SendInput` nomme par leur place physique.
pub fn lot(action: &Action, x: u16, y: u16, inverses: bool) -> Vec<Evenement> {
    let mut lot = vec![Evenement::Pointeur { x, y }];
    match *action {
        Action::Clic { double, droit } => {
            let droit = droit != inverses;
            for _ in 0..if double { 2 } else { 1 } {
                lot.push(Evenement::Bouton {
                    droit,
                    relache: false,
                });
                lot.push(Evenement::Bouton {
                    droit,
                    relache: true,
                });
            }
        }
        Action::Molette(crans) => lot.push(Evenement::Molette {
            delta: crans.signum() * CRAN,
        }),
    }
    lot
}

/// `clic` ou `molette`, de la fenêtre retenue au dernier envoi, dans l'ordre du module.
pub(crate) fn pointer(p: &Pointage, s: &mut Suivi, b: &mut dyn Bureau) -> Result<Issue, Arret> {
    let prepare = preparer_le_geste(&p.cible, None, s, b)?;
    exiger_les_modificateurs_relaches(b)?;
    if !b.sensible_au_dpi() {
        return Err(echec("pilote n'est pas sensible au DPI"));
    }
    let inverses = b.boutons_inverses();
    let unites = match p.action {
        Action::Clic { .. } => 1,
        Action::Molette(crans) => usize::try_from(crans.unsigned_abs()).unwrap_or(usize::MAX),
    };
    let r = prepare.r.clone();
    let w = prepare.w.id;
    let mut g = Garde {
        r: prepare.r,
        juges: prepare.juges,
        keepassxc: false,
        arbre_de: None,
        arbre: Vec::new(),
    };
    for partis in 0..unites {
        let mut vise = None;
        let mut entre = |_: &PremierPlan, tous: &[Processus], b: &mut dyn Bureau| {
            let (point, virtuel, sous) = juger_le_point(w, (p.x, p.y), &r, tous, b)?;
            vise = Some((point, virtuel));
            Ok(sous)
        };
        match garder_l_unite(&mut g, b, Some(&mut entre))? {
            Avant::Part { .. } => {}
            Avant::Change | Avant::FocusIllisible => {
                return Err(Arret::Refus(format!(
                    "{CHANGE}{partis} unités sur {unites} sont parties"
                )));
            }
        }
        let (point, virtuel) = vise.ok_or_else(|| echec("point non jugé"))?;
        let (x, y) = normaliser(point, virtuel);
        let envoi = lot(&p.action, x, y, inverses);
        let inseres = s.envoyer(b, &envoi);
        insertion_complete(b, &envoi, inseres)?;
        b.attendre(CADENCE);
    }
    Ok(Issue::fait(Vec::new()))
}

/// Les lectures d'entre-deux d'une unité : la zone cliente de `w`, relue (3, « zone cliente
/// illisible »), et le bureau virtuel ; puis le point `(x, y)` de la zone, `[0, l) × [0, h)` (1,
/// « point hors de la zone cliente : <x>,<y> pour <l>×<h> »), son point d'écran dans le bureau
/// virtuel (1, « point hors de l'écran : <x>,<y> »), et la fenêtre de premier niveau sous lui,
/// acceptée comme le premier plan sur l'instantané `tous` de la garde (1, « point recouvert par une
/// autre fenêtre »). Rend le point d'écran, le bureau virtuel et le PID de la fenêtre sous le
/// point, P compris.
fn juger_le_point(
    w: IdFenetre,
    (x, y): (i32, i32),
    r: &Retenue,
    tous: &[Processus],
    b: &mut dyn Bureau,
) -> Result<(Point, Rect, u32), Arret> {
    let zone = b
        .zone_cliente(w)
        .ok_or_else(|| echec("zone cliente illisible"))?;
    let virtuel = b.bureau_virtuel();
    if !dans(i64::from(x), 0, zone.largeur) || !dans(i64::from(y), 0, zone.hauteur) {
        return Err(Arret::Refus(format!(
            "point hors de la zone cliente : {x},{y} pour {}×{}",
            zone.largeur, zone.hauteur
        )));
    }
    let hors_de_l_ecran = || Arret::Refus(format!("point hors de l'écran : {x},{y}"));
    let (ex, ey) = (
        i64::from(zone.x) + i64::from(x),
        i64::from(zone.y) + i64::from(y),
    );
    if !dans(ex, virtuel.x, virtuel.largeur) || !dans(ey, virtuel.y, virtuel.hauteur) {
        return Err(hors_de_l_ecran());
    }
    let point = Point {
        x: i32::try_from(ex).map_err(|_| hors_de_l_ecran())?,
        y: i32::try_from(ey).map_err(|_| hors_de_l_ecran())?,
    };
    let sous = b
        .fenetre_sous(point)
        .filter(|q| accepte(Some(q), r, tous))
        .ok_or_else(|| Arret::Refus("point recouvert par une autre fenêtre".into()))?;
    Ok((point, virtuel, sous.pid))
}

/// Vrai si `v` est dans `[debut, debut + etendue)`.
fn dans(v: i64, debut: i32, etendue: u32) -> bool {
    let debut = i64::from(debut);
    v >= debut && v < debut + i64::from(etendue)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domaine::bureau::Evenement;
    use crate::domaine::bureau::Point;
    use crate::domaine::bureau::Rect;
    use crate::domaine::faux::AppelFaux;
    use crate::domaine::faux::FauxBureau;
    use crate::domaine::fenetre::IdFenetre;
    use crate::domaine::fenetre::PremierPlan;
    use crate::domaine::fenetre::essai::p;
    use crate::domaine::fenetre::essai::pp;
    use crate::domaine::gestes::CADENCE;
    use crate::domaine::gestes::essai::appele;
    use crate::domaine::gestes::essai::compte;
    use crate::domaine::gestes::essai::premier_plan_juste_avant;
    use crate::domaine::gestes::essai::x;
    use crate::domaine::sortie::Arret;
    use crate::domaine::sortie::Issue;
    use crate::domaine::touches::CRAN;
    use crate::domaine::touches::vk;
    use std::collections::VecDeque;

    fn refus(m: &str) -> Issue {
        Issue::arret(Arret::Refus(m.into()))
    }

    fn echoue(m: &str) -> Issue {
        Issue::arret(Arret::Echec(format!("échec du système : {m}")))
    }

    /// Le rectangle à (`x`, `y`), de `l` × `h`.
    fn v(x: i32, y: i32, l: u32, h: u32) -> Rect {
        Rect {
            x,
            y,
            largeur: l,
            hauteur: h,
        }
    }

    /// La fenêtre 9 d'un processus 300, hors de l'arbre de P.
    fn autre() -> PremierPlan {
        pp(9, 300, vec![])
    }

    /// Le faux bureau, la zone cliente de 800 × 600 à (`zx`, `zy`), le bureau virtuel `virtuel`.
    fn zone_a(zx: i32, zy: i32, virtuel: Rect) -> FauxBureau {
        let mut b = FauxBureau::avec_appli();
        b.zones = VecDeque::from([Some(v(zx, zy, 800, 600))]);
        b.virtuel = virtuel;
        b
    }

    /// Vrai si un déplacement absolu du pointeur est parti.
    fn pointeur_envoye(b: &FauxBureau) -> bool {
        b.envois()
            .iter()
            .flatten()
            .any(|e| matches!(e, Evenement::Pointeur { .. }))
    }

    /// Le déplacement absolu de chaque envoi qui en porte un, dans l'ordre.
    fn pointeurs(b: &FauxBureau) -> Vec<(u16, u16)> {
        b.envois()
            .iter()
            .flatten()
            .filter_map(|e| match *e {
                Evenement::Pointeur { x, y } => Some((x, y)),
                _ => None,
            })
            .collect()
    }

    fn bouton(droit: bool, relache: bool) -> Evenement {
        Evenement::Bouton { droit, relache }
    }

    #[test]
    fn normalisation_vise_le_quart_du_pixel() {
        let e = v(0, 0, 1024, 768);
        assert_eq!(normaliser(Point { x: 0, y: 0 }, e), (16, 21));
        assert_eq!(normaliser(Point { x: 512, y: 384 }, e), (32784, 32789));
        assert_eq!(normaliser(Point { x: 1023, y: 767 }, e), (65488, 65472));
        let d = v(-1920, 0, 3840, 1080);
        assert_eq!(normaliser(Point { x: -1920, y: 0 }, d).0, 4);
        assert_eq!(normaliser(Point { x: 0, y: 0 }, d).0, 32772);
        // Au-delà de 8 192 px, le produit dépasse i32.
        let w = v(0, 0, 16_384, 1080);
        assert_eq!(normaliser(Point { x: 8_192, y: 0 }, w).0, 32_769);
        assert_eq!(normaliser(Point { x: 16_383, y: 0 }, w).0, 65_533);
    }

    #[test]
    fn clic_envoie_un_seul_lot() {
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(&mut b, "clic --fenetre appli-essai --x 10 --y 20"),
            Issue::fait(Vec::new())
        );
        assert_eq!(
            b.envois(),
            vec![vec![
                Evenement::Pointeur { x: 3763, y: 13365 },
                bouton(false, false),
                bouton(false, true),
            ]]
        );
    }

    #[test]
    fn double_clic_un_seul_lot_de_cinq() {
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(&mut b, "clic --fenetre appli-essai --x 10 --y 20 --double"),
            Issue::fait(Vec::new())
        );
        assert_eq!(
            b.envois(),
            vec![vec![
                Evenement::Pointeur { x: 3763, y: 13365 },
                bouton(false, false),
                bouton(false, true),
                bouton(false, false),
                bouton(false, true),
            ]]
        );
    }

    #[test]
    fn clic_droit_porte_le_bouton_droit() {
        let mut b = FauxBureau::avec_appli();
        x(&mut b, "clic --fenetre appli-essai --x 10 --y 20 --droit");
        assert_eq!(
            b.envois(),
            vec![vec![
                Evenement::Pointeur { x: 3763, y: 13365 },
                bouton(true, false),
                bouton(true, true),
            ]]
        );
        let mut b = FauxBureau::avec_appli();
        x(
            &mut b,
            "clic --fenetre appli-essai --x 10 --y 20 --double --droit",
        );
        let envois = b.envois();
        assert_eq!(envois.len(), 1);
        assert_eq!(envois[0].len(), 5);
        assert!(
            envois[0][1..]
                .iter()
                .all(|e| matches!(e, Evenement::Bouton { droit: true, .. }))
        );
    }

    #[test]
    fn boutons_inverses_echangent_les_boutons() {
        let mut b = FauxBureau::avec_appli();
        b.inverses = true;
        x(&mut b, "clic --fenetre appli-essai --x 10 --y 20");
        assert_eq!(
            b.envois()[0][1..],
            [bouton(true, false), bouton(true, true)]
        );
        let mut b = FauxBureau::avec_appli();
        b.inverses = true;
        x(&mut b, "clic --fenetre appli-essai --x 10 --y 20 --droit");
        assert_eq!(
            b.envois()[0][1..],
            [bouton(false, false), bouton(false, true)]
        );
    }

    #[test]
    fn molette_un_lot_par_cran() {
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(
                &mut b,
                "molette --fenetre appli-essai --x 10 --y 20 --crans -3"
            ),
            Issue::fait(Vec::new())
        );
        let cran = vec![
            Evenement::Pointeur { x: 3763, y: 13365 },
            Evenement::Molette { delta: -CRAN },
        ];
        assert_eq!(b.envois(), vec![cran.clone(), cran.clone(), cran]);
        for i in (0..b.appels.len()).filter(|&i| matches!(b.appels[i], AppelFaux::Envoi(_))) {
            assert_eq!(b.appels.get(i + 1), Some(&AppelFaux::Attendre(CADENCE)));
        }
        let mut b = FauxBureau::avec_appli();
        x(
            &mut b,
            "molette --fenetre appli-essai --x 10 --y 20 --crans 2",
        );
        let cran = vec![
            Evenement::Pointeur { x: 3763, y: 13365 },
            Evenement::Molette { delta: CRAN },
        ];
        assert_eq!(b.envois(), vec![cran.clone(), cran]);
    }

    #[test]
    fn point_hors_de_la_zone_cliente_sort_en_1() {
        for (px, py) in [(800, 10), (-1, 10), (10, 600), (10, -1)] {
            for geste in ["clic", "molette"] {
                let mut b = FauxBureau::avec_appli();
                let crans = if geste == "molette" { " --crans 1" } else { "" };
                assert_eq!(
                    x(
                        &mut b,
                        &format!("{geste} --fenetre appli-essai --x {px} --y {py}{crans}")
                    ),
                    refus(&format!(
                        "point hors de la zone cliente : {px},{py} pour 800×600"
                    )),
                    "{geste} {px},{py}"
                );
                assert!(!pointeur_envoye(&b), "{geste} {px},{py}");
            }
        }
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(&mut b, "clic --fenetre appli-essai --x 799 --y 599"),
            Issue::fait(Vec::new())
        );
    }

    #[test]
    fn clic_refuse_un_point_hors_de_l_ecran() {
        let ecran = v(0, 0, 1920, 1080);
        let clic = |zx: i32, zy: i32, virtuel: Rect, px: i32, py: i32| {
            let mut b = zone_a(zx, zy, virtuel);
            let i = x(
                &mut b,
                &format!("clic --fenetre appli-essai --x {px} --y {py}"),
            );
            (i, pointeur_envoye(&b))
        };
        let passe = (Issue::fait(Vec::new()), true);
        let hors = |px: i32, py: i32| (refus(&format!("point hors de l'écran : {px},{py}")), false);
        assert_eq!(clic(1820, 0, ecran, 99, 10), passe);
        assert_eq!(clic(1820, 0, ecran, 100, 10), hors(100, 10));
        assert_eq!(clic(0, 980, ecran, 10, 99), passe);
        assert_eq!(clic(0, 980, ecran, 10, 100), hors(10, 100));
        assert_eq!(clic(-10, -10, ecran, 9, 10), hors(9, 10));
        assert_eq!(clic(-10, -10, ecran, 10, 10), passe);
        assert_eq!(clic(-10, -10, ecran, 10, 9), hors(10, 9));
        let double = v(-1920, 0, 3840, 1080);
        assert_eq!(clic(-1950, 200, double, 10, 10), hors(10, 10));
        assert_eq!(clic(-1950, 200, double, 30, 10), passe);
    }

    #[test]
    fn clic_refuse_un_point_recouvert_dans_le_domaine() {
        for sous in [Some(autre()), None] {
            let mut b = FauxBureau::avec_appli();
            b.sous_le_point = sous.clone();
            assert_eq!(
                x(&mut b, "clic --fenetre appli-essai --x 10 --y 20"),
                refus("point recouvert par une autre fenêtre"),
                "{sous:?}"
            );
            assert!(b.envois().is_empty(), "{sous:?}");
        }
    }

    #[test]
    fn clic_sur_un_dialogue_de_w_passe() {
        let mut b = FauxBureau::avec_appli();
        b.sous_le_point = Some(pp(2, 100, vec![IdFenetre(1)]));
        assert_eq!(
            x(&mut b, "clic --fenetre appli-essai --x 10 --y 20"),
            Issue::fait(Vec::new())
        );
        assert_eq!(b.envois().len(), 1);
    }

    #[test]
    fn zone_cliente_illisible_sort_en_3() {
        let mut b = FauxBureau::avec_appli();
        b.zones = VecDeque::from([None]);
        assert_eq!(
            x(&mut b, "clic --fenetre appli-essai --x 10 --y 20"),
            echoue("zone cliente illisible")
        );
        assert!(b.envois().is_empty());
    }

    #[test]
    fn pointeur_sans_dpi_par_ecran_sort_en_3() {
        for s in [
            "clic --fenetre appli-essai --x 10 --y 20",
            "molette --fenetre appli-essai --x 10 --y 20 --crans 1",
        ] {
            let mut b = FauxBureau::avec_appli();
            b.dpi_par_ecran = false;
            assert_eq!(
                x(&mut b, s),
                echoue("pilote n'est pas sensible au DPI"),
                "{s}"
            );
            assert!(
                !appele(&b, |a| matches!(a, AppelFaux::ZoneCliente(_))),
                "{s}"
            );
            assert!(b.envois().is_empty(), "{s}");
        }
        // Après les positions 3 à 11 : l'activation demandée, puis les touches relues.
        let mut b = FauxBureau::avec_appli();
        b.premier_plan = None;
        b.dpi_par_ecran = false;
        assert_eq!(
            x(&mut b, "clic --fenetre appli-essai --x 10 --y 20"),
            echoue("pilote n'est pas sensible au DPI")
        );
        assert!(appele(&b, |a| matches!(a, AppelFaux::Demande(_))));
        let touches = b
            .appels
            .iter()
            .rposition(|a| *a == AppelFaux::TouchesEnfoncees)
            .unwrap();
        assert_eq!(b.appels.get(touches + 1), Some(&AppelFaux::SensibleAuDpi));
    }

    #[test]
    fn molette_s_arrete_quand_le_premier_plan_change() {
        let mut b = FauxBureau::avec_appli();
        b.vol = Some((1, autre()));
        assert_eq!(
            x(
                &mut b,
                "molette --fenetre appli-essai --x 10 --y 20 --crans 3"
            ),
            refus("le premier plan a changé : 1 unités sur 3 sont parties")
        );
        assert_eq!(b.envois().len(), 1);
    }

    #[test]
    fn chaque_unite_relit_le_point() {
        let mut b = FauxBureau::avec_appli();
        b.zones = VecDeque::from([Some(v(100, 200, 800, 600)), Some(v(300, 200, 800, 600))]);
        assert_eq!(
            x(
                &mut b,
                "molette --fenetre appli-essai --x 10 --y 20 --crans 2"
            ),
            Issue::fait(Vec::new())
        );
        let virtuel = b.virtuel;
        assert_eq!(
            pointeurs(&b),
            vec![
                normaliser(Point { x: 110, y: 220 }, virtuel),
                normaliser(Point { x: 310, y: 220 }, virtuel),
            ]
        );
        assert_eq!(
            compte(&b, &AppelFaux::FenetreSous(Point { x: 110, y: 220 })),
            1
        );
        assert_eq!(
            compte(&b, &AppelFaux::FenetreSous(Point { x: 310, y: 220 })),
            1
        );
        let envois: Vec<usize> = (0..b.appels.len())
            .filter(|&i| matches!(b.appels[i], AppelFaux::Envoi(_)))
            .collect();
        let mut debut = 0;
        for &i in &envois {
            let segment = &b.appels[debut..i];
            for lu in [
                AppelFaux::ZoneCliente(IdFenetre(1)),
                AppelFaux::BureauVirtuel,
            ] {
                assert!(segment.contains(&lu), "{lu:?} avant l'envoi {i}");
            }
            assert!(
                segment
                    .iter()
                    .any(|a| matches!(a, AppelFaux::FenetreSous(_))),
                "avant l'envoi {i}"
            );
            debut = i + 1;
        }
        assert_eq!(compte(&b, &AppelFaux::BoutonsInverses), 1);
        // Les boutons se lisent avant le premier plan accepté de la première garde : le dernier
        // triplet avant la première lecture de la zone cliente.
        let inverses = b
            .appels
            .iter()
            .position(|a| *a == AppelFaux::BoutonsInverses)
            .unwrap();
        let zone = b
            .appels
            .iter()
            .position(|a| *a == AppelFaux::ZoneCliente(IdFenetre(1)))
            .unwrap();
        let premiere_garde = b.appels[..zone]
            .windows(3)
            .rposition(|w| {
                *w == [
                    AppelFaux::PremierPlan,
                    AppelFaux::Processus,
                    AppelFaux::PremierPlan,
                ]
            })
            .unwrap();
        assert!(inverses < premiere_garde, "{:?}", b.appels);
    }

    #[test]
    fn niveau_d_un_dialogue_sous_le_point() {
        let dialogue = |niveau: u32| {
            let mut b = FauxBureau::avec_appli();
            b.processus.push(p(101, 100, "fils.exe", Some(6)));
            b.sous_le_point = Some(pp(2, 101, vec![IdFenetre(1)]));
            b.niveaux = vec![(101, Some(niveau))];
            b
        };
        let mut b = dialogue(0x3000);
        assert_eq!(
            x(&mut b, "clic --fenetre appli-essai --x 10 --y 20"),
            refus("fenêtre plus élevée que pilote")
        );
        assert!(b.envois().is_empty());
        let mut b = dialogue(0x2000);
        b.niveaux = vec![(101, None)];
        assert_eq!(
            x(&mut b, "clic --fenetre appli-essai --x 10 --y 20"),
            refus("niveau d'intégrité illisible")
        );
        assert!(b.envois().is_empty());
        // Le jumeau de `premier_plan_verifie_avant_chaque_unite` sous un dialogue d'un autre
        // processus : son niveau, puis celui de pilote, se lisent entre la fenêtre sous le point
        // et la seule relecture.
        let mut b = dialogue(0x2000);
        assert_eq!(
            x(
                &mut b,
                "molette --fenetre appli-essai --x 10 --y 20 --crans 3"
            ),
            Issue::fait(Vec::new())
        );
        assert_eq!(b.envois().len(), 3);
        assert_eq!(compte(&b, &AppelFaux::Niveau(Some(101))), 1);
        assert!(premier_plan_juste_avant(&b), "{:?}", b.appels);
        let envoi = b
            .appels
            .iter()
            .position(|a| matches!(a, AppelFaux::Envoi(_)))
            .unwrap();
        let sous = b.appels[..envoi]
            .iter()
            .rposition(|a| matches!(a, AppelFaux::FenetreSous(_)))
            .unwrap();
        assert_eq!(
            b.appels[sous + 1..envoi],
            [
                AppelFaux::Niveau(Some(101)),
                AppelFaux::Niveau(None),
                AppelFaux::PremierPlan
            ]
        );
    }

    // Le jumeau de `premier_plan_verifie_avant_chaque_unite` pour le pointeur : avant chaque
    // envoi, le premier plan accepté, la zone cliente, le bureau virtuel et la fenêtre sous le
    // point, puis une seule relecture du premier plan, sans instantané après la fenêtre sous le
    // point.
    #[test]
    fn premier_plan_juste_avant_chaque_envoi_du_pointeur() {
        for s in [
            "clic --fenetre appli-essai --x 10 --y 20",
            "clic --fenetre appli-essai --x 10 --y 20 --double",
            "molette --fenetre appli-essai --x 10 --y 20 --crans 3",
        ] {
            let mut b = FauxBureau::avec_appli();
            assert_eq!(x(&mut b, s), Issue::fait(Vec::new()), "{s}");
            assert!(premier_plan_juste_avant(&b), "{s} : {:?}", b.appels);
            for i in (0..b.appels.len()).filter(|&i| matches!(b.appels[i], AppelFaux::Envoi(_))) {
                let avant = &b.appels[..i];
                let sous = avant
                    .iter()
                    .rposition(|a| matches!(a, AppelFaux::FenetreSous(_)))
                    .expect("une fenêtre sous le point");
                assert_eq!(avant[sous + 1..], [AppelFaux::PremierPlan], "{s}");
                let triplet = avant[..sous]
                    .windows(3)
                    .rposition(|w| {
                        *w == [
                            AppelFaux::PremierPlan,
                            AppelFaux::Processus,
                            AppelFaux::PremierPlan,
                        ]
                    })
                    .expect("le premier plan accepté");
                let entre = &avant[triplet + 3..sous];
                assert!(entre.contains(&AppelFaux::ZoneCliente(IdFenetre(1))), "{s}");
                assert!(entre.contains(&AppelFaux::BureauVirtuel), "{s}");
            }
        }
    }

    #[test]
    fn clic_prend_les_gardes() {
        let mut b = FauxBureau::avec_appli();
        b.touches_avant = vec![vk::CTRL_G];
        assert_eq!(
            x(&mut b, "clic --fenetre appli-essai --x 10 --y 20"),
            refus("touche de modification enfoncée")
        );
        assert!(!pointeur_envoye(&b));
        // La position 11 : les touches relues après l'activation.
        let mut b = FauxBureau::avec_appli();
        b.premier_plan = None;
        b.touches_apres = vec![vk::CTRL_G];
        assert_eq!(
            x(&mut b, "clic --fenetre appli-essai --x 10 --y 20"),
            refus("touche de modification enfoncée")
        );
        assert!(appele(&b, |a| matches!(a, AppelFaux::Demande(_))));
        assert!(!pointeur_envoye(&b));
        let mut b = FauxBureau::avec_appli();
        b.niveau_cible = Some(0x3000);
        assert_eq!(
            x(&mut b, "clic --fenetre appli-essai --x 10 --y 20"),
            refus("fenêtre plus élevée que pilote")
        );
        assert!(b.envois().is_empty());
    }

    #[test]
    fn clic_insere_en_partie_relache_le_bouton() {
        let mut b = FauxBureau::avec_appli();
        b.insertions = VecDeque::from([2, 1]);
        assert_eq!(
            x(&mut b, "clic --fenetre appli-essai --x 10 --y 20"),
            echoue("SendInput a inséré 2 événements sur 3 ; relâchement : 1 sur 1")
        );
    }

    // Rien d'inséré sort en 3, quel que soit le premier plan relu : le pointeur ne rejuge pas le
    // premier plan après l'envoi, à la différence de la frappe (ADR-0006, « Les codes de sortie »).
    #[test]
    fn clic_non_insere_sort_en_3() {
        for vole in [false, true] {
            let mut b = FauxBureau::avec_appli();
            b.insertions = VecDeque::from([0]);
            if vole {
                b.vol = Some((1, autre()));
            }
            assert_eq!(
                x(&mut b, "clic --fenetre appli-essai --x 10 --y 20"),
                echoue("SendInput a inséré 0 événements sur 3"),
                "{vole}"
            );
            assert_eq!(b.envois().len(), 1, "{vole}");
        }
    }

    // Le jumeau d'`ajout_au_journal_rate_apres_un_geste_sort_en_3` pour le pointeur : l'envoi
    // compte comme un geste, le premier plan déjà à W, sans activation.
    #[test]
    fn clic_compte_comme_un_geste() {
        for s in [
            "clic --fenetre appli-essai --x 10 --y 20",
            "molette --fenetre appli-essai --x 10 --y 20 --crans 1",
        ] {
            let mut b = FauxBureau::avec_appli();
            b.ajout_rate = true;
            assert_eq!(
                x(&mut b, s),
                echoue("le journal n'a pas reçu sa ligne"),
                "{s}"
            );
            assert_eq!(b.envois().len(), 1, "{s}");
        }
    }

    #[test]
    fn lot_par_action() {
        assert_eq!(
            lot(&Action::Molette(-2), 1, 2, true),
            vec![
                Evenement::Pointeur { x: 1, y: 2 },
                Evenement::Molette { delta: -CRAN }
            ]
        );
        assert_eq!(
            lot(&Action::Molette(5), 1, 2, false),
            vec![
                Evenement::Pointeur { x: 1, y: 2 },
                Evenement::Molette { delta: CRAN }
            ]
        );
    }
}
