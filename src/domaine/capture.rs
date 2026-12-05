//! La capture de la seule fenêtre retenue (ADR-0005, « Les captures » ; ADR-0006, « La sortie »).
//!
//! L'ordre : l'analyse et le journal, que `gestes` juge avant ; la fenêtre retenue ; KeePassXC (1) ;
//! la fenêtre réduite (1), dont `PrintWindow` ne rendrait qu'une image noire ; la sensibilité de
//! `pilote` au DPI de chaque écran (3), sans laquelle le cadre de DWM, en pixels physiques, ne
//! s'accorderait pas au rectangle de la fenêtre ; la réponse de W (3) ; la capture ; le rognage au
//! cadre de DWM ; l'image vide ou toute noire (3) ; le PNG ; puis seulement l'écriture, à la place
//! d'un fichier existant (64 si elle rate). Ni verrou, ni poste verrouillé, ni niveau d'intégrité, ni
//! touche enfoncée, ni activation : capturer n'active rien, et l'outil ne garde aucune copie de
//! l'image.

use crate::domaine::bureau::Bureau;
use crate::domaine::bureau::Image;
use crate::domaine::bureau::Rect;
use crate::domaine::cli::Cible;
use crate::domaine::gestes::Suivi;
use crate::domaine::gestes::echec_systeme;
use crate::domaine::lectures::REPONSE_MAX;
use crate::domaine::lectures::retenir_la_fenetre;
use crate::domaine::refus::keepassxc_dans;
use crate::domaine::sortie::Arret;
use crate::domaine::sortie::Issue;
use crate::domaine::sortie::Ligne;
use crate::domaine::sortie::echapper;
use crate::domaine::sortie::echec;
use crate::domaine::sortie::formater;
use std::path::Path;

const KEEPASSXC: &str = "capture refusée : fenêtre de KeePassXC";
const REDUITE: &str = "capture refusée : fenêtre réduite";

/// L'image rognée, en RGB, et la zone cliente relative à elle.
#[derive(Clone, Debug, PartialEq)]
pub struct Rogne {
    pub largeur: u32,
    pub hauteur: u32,
    pub rgb: Vec<u8>,
    pub zone: Option<Rect>,
}

/// Les bornes d'un rectangle, `(x0, y0, x1, y1)`, le bord bas droit exclu, en `i64` : rien n'y
/// déborde.
type Bornes = (i64, i64, i64, i64);

/// Les bornes de `r`.
fn bornes(r: Rect) -> Bornes {
    let (x, y) = (i64::from(r.x), i64::from(r.y));
    (x, y, x + i64::from(r.largeur), y + i64::from(r.hauteur))
}

/// L'intersection de `a` et de `b`, `None` si elle est vide.
fn intersection(a: Bornes, b: Bornes) -> Option<Bornes> {
    let i = (a.0.max(b.0), a.1.max(b.1), a.2.min(b.2), a.3.min(b.3));
    (i.0 < i.2 && i.1 < i.3).then_some(i)
}

/// L'image rognée au cadre de DWM, coupé à la fenêtre et à l'image, ou l'image entière si le cadre
/// ne se lit pas ; ses pixels passés de BGRA en RGB, l'alpha, sans objet, laissé ; la zone cliente
/// relative à l'image rognée, `None` si elle ne se lit pas. Une image vide, un cadre qui ne couvre
/// rien de la fenêtre, ou des octets qui ne couvrent pas la taille dite de l'image, sortent en 3,
/// « capture vide ».
pub fn rogner(image: &Image) -> Result<Rogne, Arret> {
    let vide = || echec("capture vide");
    let taille = u128::from(image.largeur) * u128::from(image.hauteur) * 4;
    if u128::try_from(image.bgra.len()).ok() != Some(taille) {
        return Err(vide());
    }
    let (l, h) = (i64::from(image.largeur), i64::from(image.hauteur));
    let fenetre = bornes(image.fenetre);
    let ecran = intersection(image.cadre.map_or(fenetre, bornes), fenetre).ok_or_else(vide)?;
    let dans_l_image = (
        ecran.0 - fenetre.0,
        ecran.1 - fenetre.1,
        ecran.2 - fenetre.0,
        ecran.3 - fenetre.1,
    );
    let (x0, y0, x1, y1) = intersection(dans_l_image, (0, 0, l, h)).ok_or_else(vide)?;
    let mut rgb = Vec::new();
    for y in y0..y1 {
        for x in x0..x1 {
            let i = usize::try_from((y * l + x) * 4).map_err(|_| vide())?;
            rgb.extend([image.bgra[i + 2], image.bgra[i + 1], image.bgra[i]]);
        }
    }
    let (ox, oy) = (fenetre.0 + x0, fenetre.1 + y0);
    let zone = image.client.and_then(|c| {
        Some(Rect {
            x: i32::try_from(i64::from(c.x) - ox).ok()?,
            y: i32::try_from(i64::from(c.y) - oy).ok()?,
            largeur: c.largeur,
            hauteur: c.hauteur,
        })
    });
    Ok(Rogne {
        largeur: u32::try_from(x1 - x0).map_err(|_| vide())?,
        hauteur: u32::try_from(y1 - y0).map_err(|_| vide())?,
        rgb,
        zone,
    })
}

/// Vrai si chaque composante RGB de l'image rognée vaut 0 : la fenêtre n'a rien rendu.
pub fn toute_noire(r: &Rogne) -> bool {
    r.rgb.iter().all(|&c| c == 0)
}

/// Le PNG de l'image rognée : RGB, 8 bits, sans alpha, `Compression::Fast`, fini. Un échec de
/// l'encodeur sort en 3.
pub fn png(r: &Rogne) -> Result<Vec<u8>, Arret> {
    let rate = |e: ::png::EncodingError| echec(&echapper(&format!("PNG : {e}")));
    let mut octets = Vec::new();
    let mut encodeur = ::png::Encoder::new(&mut octets, r.largeur, r.hauteur);
    encodeur.set_color(::png::ColorType::Rgb);
    encodeur.set_depth(::png::BitDepth::Eight);
    encodeur.set_compression(::png::Compression::Fast);
    let mut ecrivain = encodeur.write_header().map_err(rate)?;
    ecrivain.write_image_data(&r.rgb).map_err(rate)?;
    ecrivain.finish().map_err(rate)?;
    Ok(octets)
}

/// `capture` : la fenêtre retenue, ses refus et ses échecs dans l'ordre du module, puis le PNG
/// écrit dans `sortie`, et sa ligne : `[Capture] <chemin> largeur=<l> hauteur=<h>
/// zone-cliente=<x>,<y>,<l>,<h>`, sans la dernière clé si la zone cliente ne se lit pas. Le journal
/// nomme le processus de W.
pub(crate) fn capturer(
    cible: &Cible,
    sortie: &Path,
    s: &mut Suivi,
    b: &mut dyn Bureau,
) -> Result<Issue, Arret> {
    let (r, tous) = retenir_la_fenetre(cible, s, b)?;
    let w = r.fenetre.id;
    if keepassxc_dans(&r.fenetre, &tous) {
        return Err(Arret::Refus(KEEPASSXC.into()));
    }
    if b.est_reduite(w) {
        return Err(Arret::Refus(REDUITE.into()));
    }
    if !b.sensible_au_dpi() {
        return Err(echec("pilote n'est pas sensible au DPI"));
    }
    if !b.repond(w, REPONSE_MAX) {
        return Err(echec("la fenêtre ne répond pas"));
    }
    let image = b.capturer(w).map_err(echec_systeme)?;
    let rogne = rogner(&image)?;
    if toute_noire(&rogne) {
        return Err(echec("capture toute noire"));
    }
    let octets = png(&rogne)?;
    let chemin = sortie.display().to_string();
    b.ecrire_fichier(sortie, &octets)
        .map_err(|_| Arret::Usage(format!("fichier non écrit : {}", echapper(&chemin))))?;
    let mut champs = vec![
        ("largeur", rogne.largeur.to_string()),
        ("hauteur", rogne.hauteur.to_string()),
    ];
    if let Some(z) = rogne.zone {
        champs.push((
            "zone-cliente",
            format!("{},{},{},{}", z.x, z.y, z.largeur, z.hauteur),
        ));
    }
    Ok(Issue::fait(vec![formater(&Ligne {
        genre: "Capture",
        nom: Some(chemin),
        champs,
    })]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domaine::bureau::ErreurSysteme;
    use crate::domaine::faux::AppelFaux;
    use crate::domaine::faux::FauxBureau;
    use crate::domaine::faux::Reduction;
    use crate::domaine::faux::image_d_essai;
    use crate::domaine::fenetre::essai::p;
    use crate::domaine::gestes::essai::appele;
    use crate::domaine::gestes::essai::aucun_geste;
    use crate::domaine::gestes::essai::avec_keepassxc_par_explorer;
    use crate::domaine::gestes::essai::x;
    use crate::domaine::sortie::Arret;
    use crate::domaine::sortie::Issue;
    use std::path::PathBuf;

    fn echoue(m: &str) -> Issue {
        Issue::arret(Arret::Echec(format!("échec du système : {m}")))
    }

    fn refus(m: &str) -> Issue {
        Issue::arret(Arret::Refus(m.into()))
    }

    /// La place du premier appel que `quoi` reconnaît.
    fn place(b: &FauxBureau, quoi: fn(&AppelFaux) -> bool) -> Option<usize> {
        b.appels.iter().position(quoi)
    }

    /// Vrai si le faux n'a ni capturé, ni écrit.
    fn ni_capture_ni_ecrit(b: &FauxBureau) -> bool {
        !appele(b, |a| {
            matches!(a, AppelFaux::Capturer(_) | AppelFaux::Ecrire(_))
        }) && b.ecrits.is_empty()
    }

    #[test]
    fn rognage_garde_le_cadre_dwm() {
        let r = rogner(&image_d_essai()).unwrap();
        assert_eq!((r.largeur, r.hauteur, r.rgb.len()), (8, 7, 8 * 7 * 3));
        assert_eq!(
            r.zone,
            Some(Rect {
                x: 1,
                y: 2,
                largeur: 6,
                hauteur: 4
            })
        );
        // Le pixel (2, 3) de l'image, en RGB ; ses voisins, de la couleur du fond.
        let a = (3 * 8 + 1) * 3;
        assert_eq!(&r.rgb[a..a + 3], &[255, 0, 0]);
        assert_eq!(&r.rgb[a - 3..a], &[30, 20, 10]);
        assert_eq!(&r.rgb[a + 3..a + 6], &[30, 20, 10]);
        assert_eq!(&r.rgb[..3], &[30, 20, 10]);
    }

    #[test]
    fn rognage_coupe_ce_qui_deborde() {
        // Un cadre qui déborde de la fenêtre se coupe à elle : 3 colonnes et 2 lignes, depuis
        // (7, 6) de l'image ; la zone cliente se dit relative à l'image rognée.
        let mut i = image_d_essai();
        i.cadre = Some(Rect {
            x: 107,
            y: 106,
            largeur: 20,
            hauteur: 20,
        });
        i.client = Some(Rect {
            x: 108,
            y: 106,
            largeur: 1,
            hauteur: 1,
        });
        let r = rogner(&i).unwrap();
        assert_eq!((r.largeur, r.hauteur, r.rgb.len()), (3, 2, 3 * 2 * 3));
        assert_eq!(
            r.zone,
            Some(Rect {
                x: 1,
                y: 0,
                largeur: 1,
                hauteur: 1
            })
        );
        // Un cadre qui commence avant la fenêtre se coupe aussi : le pixel (2, 3) reste en (2, 3).
        let mut i = image_d_essai();
        i.cadre = Some(Rect {
            x: 90,
            y: 90,
            largeur: 15,
            hauteur: 15,
        });
        let r = rogner(&i).unwrap();
        assert_eq!((r.largeur, r.hauteur), (5, 5));
        let a = (3 * 5 + 2) * 3;
        assert_eq!(&r.rgb[a..a + 3], &[255, 0, 0]);
        // Une image plus petite que la fenêtre se coupe à l'image.
        let mut i = image_d_essai();
        i.largeur = 4;
        i.hauteur = 2;
        i.bgra.truncate(4 * 2 * 4);
        let r = rogner(&i).unwrap();
        assert_eq!((r.largeur, r.hauteur, r.rgb.len()), (3, 2, 3 * 2 * 3));
    }

    #[test]
    fn rognage_coupe_a_la_fenetre() {
        // Une image plus large que la fenêtre (6 colonnes sur 10) ne rend que la fenêtre : le cadre
        // de DWM se coupe à elle, et, sans cadre, l'image aussi.
        let mut i = image_d_essai();
        i.fenetre.largeur = 6;
        let r = rogner(&i).unwrap();
        assert_eq!((r.largeur, r.hauteur, r.rgb.len()), (5, 7, 5 * 7 * 3));
        let a = (3 * 5 + 1) * 3;
        assert_eq!(&r.rgb[a..a + 3], &[255, 0, 0]);
        assert_eq!(
            r.zone,
            Some(Rect {
                x: 1,
                y: 2,
                largeur: 6,
                hauteur: 4
            })
        );
        i.cadre = None;
        let r = rogner(&i).unwrap();
        assert_eq!((r.largeur, r.hauteur, r.rgb.len()), (6, 8, 6 * 8 * 3));
        // Une fenêtre en haut à gauche de l'écran principal, en coordonnées négatives.
        let mut i = image_d_essai();
        i.fenetre.x = -100;
        i.fenetre.y = -100;
        i.cadre = Some(Rect {
            x: -99,
            y: -100,
            largeur: 8,
            hauteur: 7,
        });
        i.client = Some(Rect {
            x: -98,
            y: -98,
            largeur: 6,
            hauteur: 4,
        });
        let r = rogner(&i).unwrap();
        assert_eq!((r.largeur, r.hauteur), (8, 7));
        let a = (3 * 8 + 1) * 3;
        assert_eq!(&r.rgb[a..a + 3], &[255, 0, 0]);
        assert_eq!(
            r.zone,
            Some(Rect {
                x: 1,
                y: 2,
                largeur: 6,
                hauteur: 4
            })
        );
    }

    #[test]
    fn sans_cadre_l_image_entiere() {
        let mut i = image_d_essai();
        i.cadre = None;
        i.client = None;
        let r = rogner(&i).unwrap();
        assert_eq!((r.largeur, r.hauteur, r.rgb.len()), (10, 8, 10 * 8 * 3));
        assert_eq!(r.zone, None);
        let a = (3 * 10 + 2) * 3;
        assert_eq!(&r.rgb[a..a + 3], &[255, 0, 0]);
        // Sans cadre, la zone cliente se dit relative à la fenêtre.
        let mut i = image_d_essai();
        i.cadre = None;
        assert_eq!(
            rogner(&i).unwrap().zone,
            Some(Rect {
                x: 2,
                y: 2,
                largeur: 6,
                hauteur: 4
            })
        );
    }

    #[test]
    fn capture_vide_sort_en_3() {
        let vide = Err(Arret::Echec("échec du système : capture vide".into()));
        let mut i = image_d_essai();
        i.largeur = 0;
        i.bgra.clear();
        assert_eq!(rogner(&i), vide);
        let mut i = image_d_essai();
        i.hauteur = 0;
        i.bgra.clear();
        assert_eq!(rogner(&i), vide);
        // Un cadre hors de la fenêtre, ou qui la touche sans la couvrir : au-delà, à droite, en
        // bas, ou finissant juste à son bord gauche.
        for (x, y, largeur) in [(200, 100, 8), (110, 100, 8), (101, 108, 8), (90, 100, 10)] {
            let mut i = image_d_essai();
            i.cadre = Some(Rect {
                x,
                y,
                largeur,
                hauteur: 7,
            });
            assert_eq!(rogner(&i), vide, "cadre à ({x}, {y})");
        }
        // Une fenêtre vide, sans cadre.
        let mut i = image_d_essai();
        i.cadre = None;
        i.fenetre.largeur = 0;
        assert_eq!(rogner(&i), vide);
        // Des octets qui ne couvrent pas l'image dite.
        let mut i = image_d_essai();
        i.bgra.pop();
        assert_eq!(rogner(&i), vide);
    }

    #[test]
    fn noire_se_juge_sur_le_rgb() {
        let noire = |rgb: Vec<u8>| {
            toute_noire(&Rogne {
                largeur: 1,
                hauteur: 1,
                rgb,
                zone: None,
            })
        };
        assert!(noire(vec![0, 0, 0]));
        assert!(!noire(vec![1, 0, 0]));
        assert!(!noire(vec![0, 1, 0]));
        assert!(!noire(vec![0, 0, 1]));
        assert!(!toute_noire(&rogner(&image_d_essai()).unwrap()));
    }

    #[test]
    fn png_sans_alpha() {
        let p = png(&rogner(&image_d_essai()).unwrap()).unwrap();
        assert_eq!(&p[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&p[16..24], &[0, 0, 0, 8, 0, 0, 0, 7]);
        assert_eq!((p[24], p[25]), (8, 2));
        // Le PNG est fini : il se termine par le bloc IEND.
        assert_eq!(&p[p.len() - 8..p.len() - 4], b"IEND");
    }

    #[test]
    fn capture_ecrit_le_png_et_dit_sa_ligne() {
        let mut b = FauxBureau::avec_appli();
        let i = x(&mut b, "capture --fenetre appli-essai --sortie c.png");
        assert_eq!(
            i,
            Issue::fait(vec![
                "[Capture] <c.png> largeur=8 hauteur=7 zone-cliente=1,2,6,4".into()
            ])
        );
        assert_eq!(b.ecrits.len(), 1);
        assert_eq!(b.ecrits[0].0, PathBuf::from("c.png"));
        assert_eq!(
            b.ecrits[0].1,
            png(&rogner(&image_d_essai()).unwrap()).unwrap()
        );
        assert!(aucun_geste(&b));
        // Une capture ne prend ni le verrou, ni le poste, ni le niveau, et n'ouvre pas
        // l'automatisation.
        assert!(!appele(&b, |a| matches!(
            a,
            AppelFaux::OuvrirUia(_)
                | AppelFaux::PrendreVerrou(_)
                | AppelFaux::EtatSession
                | AppelFaux::Niveau(_)
                | AppelFaux::TouchesEnfoncees
        )));
        // L'ordre : la réponse de W, en 2 000 ms, puis la capture, puis l'écriture.
        let repond = place(&b, |a| matches!(a, AppelFaux::Repond(_, _))).unwrap();
        let capture = place(&b, |a| matches!(a, AppelFaux::Capturer(_))).unwrap();
        let ecrire = place(&b, |a| matches!(a, AppelFaux::Ecrire(_))).unwrap();
        assert!(repond < capture && capture < ecrire);
        assert!(appele(&b, |a| *a
            == AppelFaux::Repond(
                crate::domaine::fenetre::IdFenetre(1),
                crate::domaine::bureau::Duree(2_000)
            )));
        assert!(appele(&b, |a| *a
            == AppelFaux::Capturer(crate::domaine::fenetre::IdFenetre(1))));
        // Le journal nomme le processus de la fenêtre retenue.
        assert_eq!(b.journal.len(), 1);
        assert!(b.journal[0].contains("\tcapture\tappli-essai\t0"));
        // Sans zone cliente lisible, la ligne n'a pas sa clé.
        let mut b = FauxBureau::avec_appli();
        if let Ok(image) = &mut b.image {
            image.client = None;
        }
        let i = x(&mut b, "capture --fenetre appli-essai --sortie c.png");
        assert_eq!(
            i,
            Issue::fait(vec!["[Capture] <c.png> largeur=8 hauteur=7".into()])
        );
        // Un chemin qui porte un `>` s'échappe.
        let mut b = FauxBureau::avec_appli();
        let i = x(&mut b, "capture --fenetre appli-essai --sortie a>b.png");
        assert_eq!(
            i,
            Issue::fait(vec![
                r"[Capture] <a\>b.png> largeur=8 hauteur=7 zone-cliente=1,2,6,4".into()
            ])
        );
    }

    #[test]
    fn capture_sans_dpi_par_ecran_sort_en_3() {
        let mut b = FauxBureau::avec_appli();
        b.dpi_par_ecran = false;
        let i = x(&mut b, "capture --fenetre appli-essai --sortie c.png");
        assert_eq!(i, echoue("pilote n'est pas sensible au DPI"));
        let reduite = place(&b, |a| matches!(a, AppelFaux::EstReduite)).unwrap();
        let dpi = place(&b, |a| matches!(a, AppelFaux::SensibleAuDpi)).unwrap();
        assert!(reduite < dpi);
        assert!(!appele(&b, |a| matches!(a, AppelFaux::Repond(_, _))));
        assert!(ni_capture_ni_ecrit(&b));
    }

    #[test]
    fn capture_refuse_une_fenetre_reduite() {
        let mut b = FauxBureau::avec_appli();
        b.reduction = Reduction::Toujours;
        let i = x(&mut b, "capture --fenetre appli-essai --sortie c.png");
        assert_eq!(i, refus("capture refusée : fenêtre réduite"));
        assert!(!appele(&b, |a| matches!(
            a,
            AppelFaux::SensibleAuDpi | AppelFaux::Repond(_, _)
        )));
        assert!(ni_capture_ni_ecrit(&b));
        assert!(aucun_geste(&b));
    }

    #[test]
    fn keepassxc_par_explorer_refuse_la_capture() {
        let mut b = avec_keepassxc_par_explorer();
        let i = x(&mut b, "capture --fenetre explorer --sortie c.png");
        assert_eq!(i, refus("capture refusée : fenêtre de KeePassXC"));
        assert!(!appele(&b, |a| matches!(a, AppelFaux::EstReduite)));
        assert!(ni_capture_ni_ecrit(&b));
        assert!(b.journal[0].contains("\tcapture\tKeePassXC\t1"));
        // De même pour une fenêtre enfant de W de KeePassXC.
        let mut b = FauxBureau::avec_appli();
        b.processus.push(p(300, 4, "KeePassXC.exe", Some(1)));
        b.fenetres[0].pids_enfants = vec![300];
        let i = x(&mut b, "capture --fenetre appli-essai --sortie c.png");
        assert_eq!(i, refus("capture refusée : fenêtre de KeePassXC"));
        assert!(ni_capture_ni_ecrit(&b));
    }

    #[test]
    fn capture_d_un_hote_qui_ne_repond_pas_sort_en_3() {
        let mut b = FauxBureau::avec_appli();
        b.repond = false;
        let i = x(&mut b, "capture --fenetre appli-essai --sortie c.png");
        assert_eq!(i, echoue("la fenêtre ne répond pas"));
        assert!(appele(&b, |a| matches!(a, AppelFaux::Repond(_, _))));
        assert!(ni_capture_ni_ecrit(&b));
    }

    #[test]
    fn capture_noire_sort_en_3() {
        let mut b = FauxBureau::avec_appli();
        if let Ok(image) = &mut b.image {
            image.bgra = [0, 0, 0, 255].repeat(10 * 8);
        }
        let i = x(&mut b, "capture --fenetre appli-essai --sortie c.png");
        assert_eq!(i, echoue("capture toute noire"));
        assert!(!appele(&b, |a| matches!(a, AppelFaux::Ecrire(_))));
        assert!(b.ecrits.is_empty());
    }

    #[test]
    fn capture_vide_n_ecrit_rien() {
        let mut b = FauxBureau::avec_appli();
        if let Ok(image) = &mut b.image {
            image.cadre = Some(Rect {
                x: 500,
                y: 500,
                largeur: 8,
                hauteur: 7,
            });
        }
        let i = x(&mut b, "capture --fenetre appli-essai --sortie c.png");
        assert_eq!(i, echoue("capture vide"));
        assert!(!appele(&b, |a| matches!(a, AppelFaux::Ecrire(_))));
    }

    #[test]
    fn capture_dans_un_dossier_absent_sort_en_64() {
        let mut b = FauxBureau::avec_appli();
        b.ecriture_ratee = true;
        let i = x(&mut b, "capture --fenetre appli-essai --sortie c.png");
        assert_eq!(
            i,
            Issue::arret(Arret::Usage("fichier non écrit : c.png".into()))
        );
        // Le chemin s'échappe.
        let i = x(&mut b, "capture --fenetre appli-essai --sortie a>b.png");
        assert_eq!(
            i,
            Issue::arret(Arret::Usage(r"fichier non écrit : a\>b.png".into()))
        );
    }

    #[test]
    fn capture_echouee_dit_le_systeme() {
        let mut b = FauxBureau::avec_appli();
        b.image = Err(ErreurSysteme("PrintWindow".into()));
        let i = x(&mut b, "capture --fenetre appli-essai --sortie c.png");
        assert_eq!(i, echoue("PrintWindow"));
        assert!(!appele(&b, |a| matches!(a, AppelFaux::Ecrire(_))));
    }
}
