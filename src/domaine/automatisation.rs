//! Les gestes de l'automatisation : `focaliser`, `invoquer`, `choisir` et `defiler` (ADR-0005,
//! « Les gestes et l'ordre des gardes » ; ADR-0006, « Les gestes de l'automatisation »).
//!
//! L'ordre : l'analyse, qui exige une option du sélecteur, et le journal, que `gestes` juge
//! avant ; les positions 3 à 10 des gestes du clavier (`preparer_le_geste`) : la fenêtre retenue,
//! le verrou, le poste verrouillé, le niveau de P, les touches enfoncées, l'activation, le refus
//! rejugé ; puis la réponse de W et l'ouverture de l'automatisation (`lectures::ouvrir`) ; l'arbre
//! de W, borné et sondé s'il est vide (`lectures::lire_l_arbre`) ; l'élément choisi (2) ; le motif
//! lu dans l'arbre (3) ; puis, avant chaque appel qui agit, la garde d'une unité
//! (`garder_l_unite`), et l'appel, compté comme un geste dès avant de partir (`Suivi::agir`). Une
//! unité y est un appel qui agit : le refus du premier plan changé dit combien en sont partis, sur
//! combien le geste en prévoyait à ce moment. Les sondes d'état de `choisir` ne font que lire :
//! elles ne demandent pas le premier plan. Aucun geste n'écrit sur la sortie standard.

use crate::domaine::bureau::Bureau;
use crate::domaine::bureau::Duree;
use crate::domaine::bureau::EtatLu;
use crate::domaine::bureau::GesteUia;
use crate::domaine::bureau::Moment;
use crate::domaine::cli::Cible;
use crate::domaine::cli::Selecteur;
use crate::domaine::element::UIA_DELAI;
use crate::domaine::element::arret_uia;
use crate::domaine::gestes::Avant;
use crate::domaine::gestes::CHANGE;
use crate::domaine::gestes::Garde;
use crate::domaine::gestes::Suivi;
use crate::domaine::gestes::garder_l_unite;
use crate::domaine::gestes::preparer_le_geste;
use crate::domaine::gestes::sonder;
use crate::domaine::lectures::DOCUMENT_VIDE_MAX;
use crate::domaine::lectures::SONDE;
use crate::domaine::lectures::admis;
use crate::domaine::lectures::lire_l_arbre;
use crate::domaine::lectures::ouvrir;
use crate::domaine::selecteur::choisir_un;
use crate::domaine::sortie::Arret;
use crate::domaine::sortie::Issue;
use crate::domaine::sortie::echec;

/// La plus longue sonde de l'état de `choisir`, après chaque bascule ou choix.
pub const ETAT_MAX: Duree = Duree(2_000);

const DELAI_PENDANT_LE_GESTE: &str =
    "délai de l'automatisation dépassé pendant le geste ; il a pu agir : relire avant de rejouer";

/// Ce que demande un geste de l'automatisation : `SetFocus`, `Invoke`, l'algorithme de `choisir`,
/// ou `SetScrollPercent` vertical, au pourcentage donné.
#[derive(Clone, Debug, PartialEq)]
pub enum Demande {
    Focaliser,
    Invoquer,
    Choisir,
    Defiler(u8),
}

/// Un geste de l'automatisation, tel que l'analyse le rend.
#[derive(Clone, Debug, PartialEq)]
pub struct Automatisation {
    pub cible: Cible,
    pub selecteur: Selecteur,
    pub demande: Demande,
}

/// Le geste `a`, de la fenêtre retenue au dernier appel qui agit, dans l'ordre du module.
pub(crate) fn automatiser(
    a: &Automatisation,
    s: &mut Suivi,
    b: &mut dyn Bureau,
) -> Result<Issue, Arret> {
    let p = preparer_le_geste(&a.cible, None, s, b)?;
    ouvrir(p.w.id, b)?;
    let fin = Moment(b.maintenant().0.saturating_add(DOCUMENT_VIDE_MAX.0));
    let arbre = lire_l_arbre(p.w.id, fin, &admis(&p.r, &p.tous), b)?;
    let i = choisir_un(&arbre, &a.selecteur)?;
    let e = &arbre[i];
    let mut g = Garde {
        r: p.r,
        juges: p.juges,
        keepassxc: false,
        arbre_de: None,
        arbre: Vec::new(),
    };
    let mut agir = |geste: GesteUia, partis: usize, prevus: usize, b: &mut dyn Bureau| {
        agir_garde(&mut g, s, b, (i, geste), (partis, prevus))
    };
    match a.demande {
        Demande::Focaliser => agir(GesteUia::Focaliser, 0, 1, b)?,
        Demande::Invoquer if e.invocable => agir(GesteUia::Invoquer, 0, 1, b)?,
        Demande::Invoquer => return Err(echec("l'élément n'offre pas le motif Invoke")),
        Demande::Defiler(n) => match e.defile {
            None => return Err(echec("l'élément n'offre pas le motif Scroll")),
            Some(d) if !d.vertical => {
                return Err(echec("l'élément ne défile pas verticalement"));
            }
            Some(_) => agir(GesteUia::Defiler(n), 0, 1, b)?,
        },
        Demande::Choisir => match (e.coche, e.choisi) {
            (Some(1), _) | (None, Some(true)) => {}
            (Some(avant), _) => {
                agir(GesteUia::Basculer, 0, 1, b)?;
                let apres = sonder_l_etat(i, Some(avant), |l| l.coche, b)?;
                if apres != Some(1) {
                    agir(GesteUia::Basculer, 1, 2, b)?;
                    if sonder_l_etat(i, apres, |l| l.coche, b)? != Some(1) {
                        return Err(echec("l'élément n'est pas coché après deux bascules"));
                    }
                }
            }
            (None, Some(false)) => {
                agir(GesteUia::Choisir, 0, 1, b)?;
                sonder_l_etat(i, Some(false), |l| l.choisi, b)?;
            }
            (None, None) => return Err(echec("l'élément n'offre ni Toggle ni SelectionItem")),
        },
    }
    Ok(Issue::fait(Vec::new()))
}

/// La garde d'une unité (`garder_l_unite`, sans lecture propre au geste), puis l'appel qui agit
/// `geste` sur l'élément, compté avant de partir (`Suivi::agir`). Le premier plan changé refuse
/// (1, « le premier plan a changé : <partis> unités sur <prevus> sont parties ») ; un délai dépassé
/// rendu par l'appel lui-même sort en 3 en disant qu'il a pu agir ; toute autre erreur, par
/// `arret_uia`.
fn agir_garde(
    g: &mut Garde,
    s: &mut Suivi,
    b: &mut dyn Bureau,
    (i, geste): (usize, GesteUia),
    (partis, prevus): (usize, usize),
) -> Result<(), Arret> {
    match garder_l_unite(g, b, None)? {
        Avant::Part { .. } => {}
        Avant::Change | Avant::FocusIllisible => {
            return Err(Arret::Refus(format!(
                "{CHANGE}{partis} unités sur {prevus} sont parties"
            )));
        }
    }
    s.agir(b, i, geste).map_err(|e| {
        if e.code == UIA_DELAI {
            echec(DELAI_PENDANT_LE_GESTE)
        } else {
            arret_uia(&e)
        }
    })
}

/// L'état de l'élément `i`, relu tout de suite puis toutes les `SONDE`, `ETAT_MAX` au plus, jusqu'à
/// ce que la part qu'en tire `part` diffère d'`avant` : la nouvelle part, ou 3, « l'état n'a pas
/// changé en 2 s ». Une relecture ratée sort aussitôt, par `arret_uia`. Elle ne demande pas le
/// premier plan : elle ne fait que lire.
fn sonder_l_etat<T: PartialEq>(
    i: usize,
    avant: T,
    part: impl Fn(EtatLu) -> T,
    b: &mut dyn Bureau,
) -> Result<T, Arret> {
    sonder(b, SONDE, ETAT_MAX, |b: &mut dyn Bureau| {
        let lu = part(b.relire_l_etat(i).map_err(|e| arret_uia(&e))?);
        Ok((lu != avant).then_some(lu))
    })?
    .ok_or_else(|| echec("l'état n'a pas changé en 2 s"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domaine::bureau::ErreurUia;
    use crate::domaine::bureau::EtatLu;
    use crate::domaine::bureau::EtatVerrou;
    use crate::domaine::bureau::GesteUia;
    use crate::domaine::element::Defile;
    use crate::domaine::element::UIA_DELAI;
    use crate::domaine::element::UIA_DISPARU;
    use crate::domaine::element::UIA_INACTIF;
    use crate::domaine::element::UIA_NON_PRIS;
    use crate::domaine::element::essai::arbre_d_essai;
    use crate::domaine::element::essai::vide;
    use crate::domaine::faux::AppelFaux;
    use crate::domaine::faux::FauxBureau;
    use crate::domaine::fenetre::IdFenetre;
    use crate::domaine::fenetre::essai::p;
    use crate::domaine::fenetre::essai::pp;
    use crate::domaine::gestes::essai::appele;
    use crate::domaine::gestes::essai::compte;
    use crate::domaine::gestes::essai::ecoule;
    use crate::domaine::gestes::essai::possedee;
    use crate::domaine::gestes::essai::premier_plan_juste_avant;
    use crate::domaine::gestes::essai::x;
    use crate::domaine::sortie::Arret;
    use crate::domaine::sortie::Issue;
    use std::collections::VecDeque;

    /// Le début de chaque ligne du journal du faux bureau : sa date, puis sa session.
    const TETE: &str = "2026-11-22T10:20:30\tsession-essai\t";

    fn introuvable(m: &str) -> Issue {
        Issue::arret(Arret::Introuvable(m.into()))
    }

    fn refus(m: &str) -> Issue {
        Issue::arret(Arret::Refus(m.into()))
    }

    fn echoue(m: &str) -> Issue {
        Issue::arret(Arret::Echec(format!("échec du système : {m}")))
    }

    fn usage(m: &str) -> Issue {
        Issue::arret(Arret::Usage(m.into()))
    }

    /// L'état relu d'une case à cocher : Toggle à `c`, sans SelectionItem.
    fn etat(c: i32) -> EtatLu {
        EtatLu {
            coche: Some(c),
            choisi: None,
        }
    }

    /// L'état relu d'un bouton radio : SelectionItem à `c`, sans Toggle.
    fn choisi(c: bool) -> EtatLu {
        EtatLu {
            coche: None,
            choisi: Some(c),
        }
    }

    /// Une erreur de l'automatisation de ce code.
    fn erreur(code: u32) -> ErreurUia {
        ErreurUia {
            code,
            texte: format!("essai : 0x{code:08X}"),
        }
    }

    /// Le faux bureau, la fenêtre 9 d'un processus 300 volant le premier plan.
    fn voleur() -> crate::domaine::fenetre::PremierPlan {
        pp(9, 300, vec![])
    }

    /// Le faux bureau, au premier plan un dialogue de W (la fenêtre 2) d'un processus 101, fils de
    /// P, à ce niveau d'intégrité.
    fn sous_un_dialogue(niveau: Option<u32>) -> FauxBureau {
        let mut b = FauxBureau::avec_appli();
        b.processus.push(p(101, 100, "fils.exe", Some(6)));
        b.premier_plan = Some(pp(2, 101, vec![IdFenetre(1)]));
        b.niveaux = vec![(101, niveau)];
        b
    }

    /// Le faux bureau, le bouton radio « Toutes » de « Couleur » (8) non choisi dans l'arbre.
    fn radio_non_choisi() -> FauxBureau {
        let mut b = FauxBureau::avec_appli();
        for a in &mut b.arbres {
            a[8].choisi = Some(false);
        }
        b
    }

    /// Les `Agir` reçus, dans l'ordre.
    fn agis(b: &FauxBureau) -> Vec<AppelFaux> {
        b.appels
            .iter()
            .filter(|a| matches!(a, AppelFaux::Agir(..)))
            .cloned()
            .collect()
    }

    /// La place du premier appel que `quoi` reconnaît.
    fn place(b: &FauxBureau, quoi: fn(&AppelFaux) -> bool) -> usize {
        b.appels.iter().position(quoi).expect("un appel attendu")
    }

    #[test]
    fn invoquer_agit_apres_le_premier_plan() {
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(&mut b, "invoquer --fenetre appli-essai --nom Départ"),
            Issue::fait(Vec::new())
        );
        let apres = b
            .appels
            .iter()
            .skip_while(|a| !matches!(a, AppelFaux::LireArbre(_)))
            .cloned()
            .collect::<Vec<_>>();
        assert!(apres.contains(&AppelFaux::PremierPlan));
        assert_eq!(compte(&b, &AppelFaux::Agir(3, GesteUia::Invoquer)), 1);
        let gardes = [
            place(&b, |a| matches!(a, AppelFaux::PrendreVerrou(_))),
            place(&b, |a| *a == AppelFaux::EtatSession),
            place(&b, |a| matches!(a, AppelFaux::Niveau(_))),
            place(&b, |a| *a == AppelFaux::TouchesEnfoncees),
        ];
        let automatisation = [
            place(&b, |a| matches!(a, AppelFaux::Repond(..))),
            place(&b, |a| matches!(a, AppelFaux::OuvrirUia(_))),
            place(&b, |a| matches!(a, AppelFaux::LireArbre(_))),
        ];
        assert!(gardes.windows(2).all(|w| w[0] < w[1]), "{:?}", b.appels);
        assert!(
            automatisation.windows(2).all(|w| w[0] < w[1]),
            "{:?}",
            b.appels
        );
        assert!(gardes[3] < automatisation[0], "{:?}", b.appels);
        // Le niveau de P, jugé à la position 6, ne se relit pas avant l'appel.
        assert_eq!(compte(&b, &AppelFaux::Niveau(Some(100))), 1);
        assert_eq!(
            b.journal,
            vec![format!("{TETE}invoquer\tappli-essai\t0\t\n")]
        );
    }

    #[test]
    fn invoquer_un_element_sans_le_geste_sort_en_3() {
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(&mut b, "invoquer --fenetre appli-essai --id titre-defilee"),
            echoue("l'élément n'offre pas le motif Invoke")
        );
        assert!(agis(&b).is_empty());
    }

    #[test]
    fn element_disparu_sort_en_2() {
        let mut b = FauxBureau::avec_appli();
        b.erreur_agir = Some(erreur(UIA_DISPARU));
        assert_eq!(
            x(&mut b, "invoquer --fenetre appli-essai --id depart"),
            introuvable("l'élément a disparu")
        );
        assert_eq!(agis(&b), vec![AppelFaux::Agir(3, GesteUia::Invoquer)]);
    }

    // Le jumeau de l'essai de la case fugace (Tâche 14) : la case que son clic retire de la page
    // disparaît pendant la sonde d'état, qui sort aussitôt en 2.
    #[test]
    fn choisir_sonde_un_element_disparu() {
        let mut b = FauxBureau::avec_appli();
        b.erreur_etat = Some(erreur(UIA_DISPARU));
        assert_eq!(
            x(&mut b, "choisir --fenetre appli-essai --id case"),
            introuvable("l'élément a disparu")
        );
        assert_eq!(agis(&b), vec![AppelFaux::Agir(6, GesteUia::Basculer)]);
        assert_eq!(compte(&b, &AppelFaux::RelireEtat(6)), 1);
        assert_eq!(ecoule(&b), 0);
    }

    #[test]
    fn invoquer_ignore_un_element_d_une_fenetre_possedee_d_un_autre_processus() {
        let mut b = FauxBureau::avec_appli();
        possedee(&mut b);
        assert_eq!(
            x(&mut b, "invoquer --fenetre appli-essai --id ok"),
            introuvable("aucun élément ne répond au sélecteur")
        );
        assert!(agis(&b).is_empty());
    }

    #[test]
    fn gestes_exigent_un_selecteur() {
        for s in ["focaliser", "invoquer", "choisir", "defiler --a 0"] {
            let mut b = FauxBureau::avec_appli();
            assert_eq!(
                x(&mut b, &format!("{s} --fenetre appli-essai")),
                usage("sélecteur vide : --nom, --contient, --type, --id, --classe ou --dans"),
                "{s}"
            );
            assert!(!appele(&b, |a| *a == AppelFaux::Fenetres), "{s}");
            assert!(
                !appele(&b, |a| matches!(a, AppelFaux::PrendreVerrou(_))),
                "{s}"
            );
        }
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(&mut b, "invoquer --fenetre appli-essai --type Bouton"),
            usage("type inconnu : Bouton")
        );
        assert!(!appele(&b, |a| *a == AppelFaux::Fenetres));
    }

    #[test]
    fn geste_d_un_hote_qui_ne_repond_pas_sort_en_3() {
        let mut b = FauxBureau::avec_appli();
        b.repond = false;
        assert_eq!(
            x(&mut b, "invoquer --fenetre appli-essai --id depart"),
            echoue("la fenêtre ne répond pas")
        );
        assert!(!appele(&b, |a| matches!(a, AppelFaux::OuvrirUia(_))));
        assert!(agis(&b).is_empty());
    }

    #[test]
    fn premier_plan_perdu_avant_le_geste() {
        let mut b = FauxBureau::avec_appli();
        b.vol_apres_l_arbre = Some((1, voleur()));
        assert_eq!(
            x(&mut b, "invoquer --fenetre appli-essai --id depart"),
            refus("le premier plan a changé : 0 unités sur 1 sont parties")
        );
        assert!(agis(&b).is_empty());
    }

    #[test]
    fn delai_pendant_le_geste_dit_qu_il_a_pu_agir() {
        let mut b = FauxBureau::avec_appli();
        b.erreur_agir = Some(erreur(UIA_DELAI));
        assert_eq!(
            x(&mut b, "invoquer --fenetre appli-essai --id depart"),
            echoue(
                "délai de l'automatisation dépassé pendant le geste ; il a pu agir : relire avant \
                 de rejouer"
            )
        );
        assert_eq!(agis(&b), vec![AppelFaux::Agir(3, GesteUia::Invoquer)]);
        assert_eq!(
            b.journal,
            vec![format!("{TETE}invoquer\tappli-essai\t3\t\n")]
        );
        // Le même délai rendu par une lecture, et non par l'appel qui agit, dit le délai seul.
        let mut b = FauxBureau::avec_appli();
        b.erreur_arbre = Some(erreur(UIA_DELAI));
        assert_eq!(
            x(&mut b, "invoquer --fenetre appli-essai --id depart"),
            echoue("délai de l'automatisation dépassé")
        );
        assert!(agis(&b).is_empty());
    }

    #[test]
    fn invoquer_un_element_inactif_sort_en_3() {
        let mut b = FauxBureau::avec_appli();
        b.erreur_agir = Some(erreur(UIA_INACTIF));
        assert_eq!(
            x(&mut b, "invoquer --fenetre appli-essai --id depart"),
            echoue("l'élément est inactif")
        );
        let mut b = FauxBureau::avec_appli();
        b.erreur_agir = Some(erreur(UIA_NON_PRIS));
        assert_eq!(
            x(&mut b, "invoquer --fenetre appli-essai --id depart"),
            echoue("l'élément refuse le geste")
        );
    }

    #[test]
    fn geste_de_l_automatisation_prend_le_verrou() {
        let mut b = FauxBureau::avec_appli();
        b.verrou = Ok(EtatVerrou::Occupe);
        assert_eq!(
            x(&mut b, "invoquer --fenetre appli-essai --id depart"),
            refus("un autre geste est en cours depuis 5 s")
        );
        assert!(!appele(&b, |a| matches!(a, AppelFaux::OuvrirUia(_))));
        assert!(!appele(&b, |a| matches!(a, AppelFaux::LireArbre(_))));
    }

    // Le geste compte dès avant l'appel qui agit, même quand il échoue : le premier plan déjà à W,
    // rien d'autre n'a agi, et la ligne perdue du journal fait sortir en 3.
    #[test]
    fn geste_compte_avant_d_agir() {
        let mut b = FauxBureau::avec_appli();
        b.erreur_agir = Some(erreur(UIA_DISPARU));
        b.ajout_rate = true;
        let perdue = echoue("le journal n'a pas reçu sa ligne");
        assert_eq!(
            x(&mut b, "invoquer --fenetre appli-essai --id depart"),
            perdue
        );
        assert!(!appele(&b, |a| matches!(
            a,
            AppelFaux::Restaurer(_) | AppelFaux::Demande(_) | AppelFaux::Envoi(_)
        )));
        let mut b = FauxBureau::avec_appli();
        b.ajout_rate = true;
        assert_eq!(
            x(&mut b, "invoquer --fenetre appli-essai --id depart"),
            perdue
        );
    }

    #[test]
    fn choisir_attend_l_etat_avant_de_rebasculer() {
        let mut b = FauxBureau::avec_appli();
        b.etats = VecDeque::from([etat(0), etat(0), etat(0), etat(1)]);
        assert_eq!(
            x(&mut b, "choisir --fenetre appli-essai --id case"),
            Issue::fait(Vec::new())
        );
        assert_eq!(agis(&b), vec![AppelFaux::Agir(6, GesteUia::Basculer)]);
        assert_eq!(ecoule(&b), 300);
    }

    #[test]
    fn choisir_rebascule_un_etat_indetermine() {
        let mut b = FauxBureau::avec_appli();
        b.etats = VecDeque::from([etat(2), etat(1)]);
        assert_eq!(
            x(&mut b, "choisir --fenetre appli-essai --id case"),
            Issue::fait(Vec::new())
        );
        assert_eq!(
            agis(&b),
            vec![
                AppelFaux::Agir(6, GesteUia::Basculer),
                AppelFaux::Agir(6, GesteUia::Basculer)
            ]
        );
        // Indéterminée dans l'arbre, décochée par la première bascule : la seconde la coche.
        let mut b = FauxBureau::avec_appli();
        for a in &mut b.arbres {
            a[6].coche = Some(2);
        }
        b.etats = VecDeque::from([etat(0), etat(1)]);
        assert_eq!(
            x(&mut b, "choisir --fenetre appli-essai --id case"),
            Issue::fait(Vec::new())
        );
        assert_eq!(agis(&b).len(), 2);
    }

    #[test]
    fn choisir_sort_en_3_si_l_etat_ne_change_pas() {
        let mut b = FauxBureau::avec_appli();
        b.etats = VecDeque::from([etat(0)]);
        assert_eq!(
            x(&mut b, "choisir --fenetre appli-essai --id case"),
            echoue("l'état n'a pas changé en 2 s")
        );
        assert_eq!(agis(&b).len(), 1);
        assert_eq!(ecoule(&b), 2000);
        // De même après la seconde bascule : la même sonde, 2 s au plus.
        let mut b = FauxBureau::avec_appli();
        b.etats = VecDeque::from([etat(2)]);
        assert_eq!(
            x(&mut b, "choisir --fenetre appli-essai --id case"),
            echoue("l'état n'a pas changé en 2 s")
        );
        assert_eq!(agis(&b).len(), 2);
        assert_eq!(ecoule(&b), 2000);
    }

    // L'arbre de W se sonde tant qu'il est vide, 2 s au plus, comme celui d'une lecture.
    #[test]
    fn geste_sonde_un_arbre_vide() {
        let mut b = FauxBureau::avec_appli();
        b.arbres = VecDeque::from([vide(), arbre_d_essai()]);
        assert_eq!(
            x(&mut b, "invoquer --fenetre appli-essai --id depart"),
            Issue::fait(Vec::new())
        );
        assert_eq!(compte(&b, &AppelFaux::LireArbre(IdFenetre(1))), 2);
        assert_eq!(ecoule(&b), 100);
        let mut b = FauxBureau::avec_appli();
        b.arbres = VecDeque::from([vide()]);
        assert_eq!(
            x(&mut b, "invoquer --fenetre appli-essai --id depart"),
            introuvable("aucun élément ne répond au sélecteur")
        );
        assert_eq!(ecoule(&b), 2000);
        assert!(agis(&b).is_empty());
    }

    #[test]
    fn choisir_sort_en_3_apres_deux_bascules() {
        let mut b = FauxBureau::avec_appli();
        b.etats = VecDeque::from([etat(2), etat(0)]);
        assert_eq!(
            x(&mut b, "choisir --fenetre appli-essai --id case"),
            echoue("l'élément n'est pas coché après deux bascules")
        );
        assert_eq!(agis(&b).len(), 2);
    }

    #[test]
    fn choisir_ne_decoche_jamais() {
        let mut b = FauxBureau::avec_appli();
        for a in &mut b.arbres {
            a[6].coche = Some(1);
        }
        assert_eq!(
            x(&mut b, "choisir --fenetre appli-essai --id case"),
            Issue::fait(Vec::new())
        );
        assert!(agis(&b).is_empty());
        assert!(!appele(&b, |a| matches!(a, AppelFaux::RelireEtat(_))));
    }

    #[test]
    fn choisir_choisit_un_bouton_radio() {
        let mut b = radio_non_choisi();
        b.etats = VecDeque::from([choisi(false), choisi(true)]);
        assert_eq!(
            x(&mut b, "choisir --fenetre appli-essai --id couleur-toutes"),
            Issue::fait(Vec::new())
        );
        assert_eq!(agis(&b), vec![AppelFaux::Agir(8, GesteUia::Choisir)]);
        assert_eq!(compte(&b, &AppelFaux::RelireEtat(8)), 2);
        assert_eq!(ecoule(&b), 100);
        let mut b = radio_non_choisi();
        b.etats = VecDeque::from([choisi(false)]);
        assert_eq!(
            x(&mut b, "choisir --fenetre appli-essai --id couleur-toutes"),
            echoue("l'état n'a pas changé en 2 s")
        );
        assert_eq!(agis(&b), vec![AppelFaux::Agir(8, GesteUia::Choisir)]);
        assert_eq!(ecoule(&b), 2000);
        // Déjà choisi dans l'arbre : rien.
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(&mut b, "choisir --fenetre appli-essai --id couleur-toutes"),
            Issue::fait(Vec::new())
        );
        assert!(agis(&b).is_empty());
    }

    #[test]
    fn choisir_sans_motif_sort_en_3() {
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(&mut b, "choisir --fenetre appli-essai --id depart"),
            echoue("l'élément n'offre ni Toggle ni SelectionItem")
        );
        assert!(agis(&b).is_empty());
    }

    #[test]
    fn sondes_d_etat_sans_premier_plan() {
        let mut b = FauxBureau::avec_appli();
        b.etats = VecDeque::from([etat(0), etat(0), etat(1)]);
        assert_eq!(
            x(&mut b, "choisir --fenetre appli-essai --id case"),
            Issue::fait(Vec::new())
        );
        let agir = place(&b, |a| matches!(a, AppelFaux::Agir(..)));
        let derniere = b
            .appels
            .iter()
            .rposition(|a| *a == AppelFaux::RelireEtat(6))
            .expect("une sonde d'état");
        assert_eq!(compte(&b, &AppelFaux::RelireEtat(6)), 3);
        assert!(
            !b.appels[agir..derniere].contains(&AppelFaux::PremierPlan),
            "{:?}",
            b.appels
        );
    }

    #[test]
    fn seconde_bascule_rejuge_le_premier_plan() {
        let mut b = FauxBureau::avec_appli();
        b.etats = VecDeque::from([etat(2), etat(1)]);
        b.vol_apres_agir = Some((1, voleur()));
        assert_eq!(
            x(&mut b, "choisir --fenetre appli-essai --id case"),
            refus("le premier plan a changé : 1 unités sur 2 sont parties")
        );
        assert_eq!(agis(&b).len(), 1);
    }

    #[test]
    fn defiler() {
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(&mut b, "defiler --fenetre appli-essai --id cadre --a 40"),
            Issue::fait(Vec::new())
        );
        assert_eq!(agis(&b), vec![AppelFaux::Agir(17, GesteUia::Defiler(40))]);
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(
                &mut b,
                "defiler --fenetre appli-essai --id titre-defilee --a 40"
            ),
            echoue("l'élément n'offre pas le motif Scroll")
        );
        assert!(agis(&b).is_empty());
        let mut b = FauxBureau::avec_appli();
        for a in &mut b.arbres {
            a[17].defile = Some(Defile {
                vertical: false,
                horizontal: true,
            });
        }
        assert_eq!(
            x(&mut b, "defiler --fenetre appli-essai --id cadre --a 40"),
            echoue("l'élément ne défile pas verticalement")
        );
        assert!(agis(&b).is_empty());
    }

    #[test]
    fn focaliser() {
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(&mut b, "focaliser --fenetre appli-essai --id champ"),
            Issue::fait(Vec::new())
        );
        assert_eq!(agis(&b), vec![AppelFaux::Agir(4, GesteUia::Focaliser)]);
    }

    #[test]
    fn ambiguite_avant_tout_geste() {
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(&mut b, "invoquer --fenetre appli-essai --nom Toutes"),
            introuvable("plusieurs éléments répondent au sélecteur : 3 ; --rang départage")
        );
        assert!(agis(&b).is_empty());
    }

    #[test]
    fn niveau_d_un_dialogue_avant_l_agir() {
        let mut b = sous_un_dialogue(Some(0x3000));
        assert_eq!(
            x(&mut b, "invoquer --fenetre appli-essai --id depart"),
            refus("fenêtre plus élevée que pilote")
        );
        assert!(agis(&b).is_empty());
    }

    /// Un réglage du faux bureau, avant la commande.
    type Regler = fn(&mut FauxBureau);

    // Le jumeau de `premier_plan_verifie_avant_chaque_unite` pour chaque geste de
    // l'automatisation : chaque `Agir` suit le premier plan accepté, ou, sous un dialogue d'un
    // autre processus, son niveau lu puis une seule relecture du premier plan.
    #[test]
    fn premier_plan_juste_avant_chaque_agir() {
        let cas: [(&str, Regler, usize); 5] = [
            ("focaliser --fenetre appli-essai --id champ", |_| {}, 1),
            ("invoquer --fenetre appli-essai --id depart", |_| {}, 1),
            (
                "choisir --fenetre appli-essai --id case",
                |b| b.etats = VecDeque::from([etat(2), etat(1)]),
                2,
            ),
            (
                "choisir --fenetre appli-essai --id couleur-toutes",
                |b| {
                    for a in &mut b.arbres {
                        a[8].choisi = Some(false);
                    }
                    b.etats = VecDeque::from([choisi(false), choisi(true)]);
                },
                1,
            ),
            ("defiler --fenetre appli-essai --id cadre --a 40", |_| {}, 1),
        ];
        for (s, regler, n) in cas {
            let mut b = FauxBureau::avec_appli();
            regler(&mut b);
            assert_eq!(x(&mut b, s), Issue::fait(Vec::new()), "{s}");
            assert_eq!(agis(&b).len(), n, "{s}");
            assert!(premier_plan_juste_avant(&b), "{s} : {:?}", b.appels);
        }
        let mut b = sous_un_dialogue(Some(0x2000));
        assert_eq!(
            x(&mut b, "invoquer --fenetre appli-essai --id depart"),
            Issue::fait(Vec::new())
        );
        assert_eq!(compte(&b, &AppelFaux::Niveau(Some(101))), 1);
        assert!(premier_plan_juste_avant(&b), "{:?}", b.appels);
    }

    #[test]
    fn constantes_par_leur_valeur() {
        assert_eq!(ETAT_MAX.0, 2_000);
    }
}
