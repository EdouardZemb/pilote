//! Les lectures : `focus`, `arbre`, `trouver`, `valeur` et `defilables` (ADR-0005, « Ce qu'on lit
//! reste dans la fenêtre retenue » et « Les valeurs secrètes ne sortent jamais » ; ADR-0006, « La
//! sortie » et « L'attente »).
//!
//! L'ordre : l'analyse et le journal, que `gestes` juge avant ; la fenêtre retenue ; la réponse de
//! W et l'ouverture de l'automatisation (`ouvrir`) ; puis la lecture. Ni verrou, ni poste
//! verrouillé, ni niveau d'intégrité, ni touche enfoncée, ni activation : lire n'active rien.
//! `focus` juge le premier plan accepté avant toute lecture de l'automatisation, puis lit l'arbre
//! de la fenêtre au premier plan accepté et le focus.
//!
//! Chaque lecture de l'arbre passe par `lire_l_arbre`, qui le borne (`admis`) et sonde un document
//! vide. Une seule échéance borne la commande, `max(DOCUMENT_VIDE_MAX, --attendre)` comptée depuis
//! sa première lecture ; `--attendre` rejoue dans ce délai les seuls jugements qui peuvent changer
//! (`attendre_que`), et l'ambiguïté, le mot de passe, le motif absent et l'élément disparu arrêtent
//! tout de suite. Aucune valeur ne se lit sans le marquage de son élément relu juste avant, ni
//! celle d'un élément marqué mot de passe, en cache, relu ou dans le focus lu (`ligne`, `valeur`).

use crate::domaine::bureau::Bureau;
use crate::domaine::bureau::DelaisUia;
use crate::domaine::bureau::Duree;
use crate::domaine::bureau::ElementLu;
use crate::domaine::bureau::Moment;
use crate::domaine::cli::Cible;
use crate::domaine::cli::Selecteur;
use crate::domaine::element::ancetres;
use crate::domaine::element::arret_uia;
use crate::domaine::element::borner;
use crate::domaine::element::document_vide;
use crate::domaine::element::ligne_d_element;
use crate::domaine::element::profondeur;
use crate::domaine::element::verifier_la_forme;
use crate::domaine::fenetre::IdFenetre;
use crate::domaine::fenetre::Retenue;
use crate::domaine::fenetre::retenir;
use crate::domaine::gestes::Suivi;
use crate::domaine::gestes::lire_fenetres_et_processus;
use crate::domaine::gestes::premier_plan_et_instantane;
use crate::domaine::gestes::sonder;
use crate::domaine::processus::Processus;
use crate::domaine::processus::arbre;
use crate::domaine::processus::processus_de;
use crate::domaine::processus::sans_exe;
use crate::domaine::refus::est_keepassxc;
use crate::domaine::refus::processus_refuse;
use crate::domaine::selecteur::candidats;
use crate::domaine::selecteur::choisir_un;
use crate::domaine::selecteur::normaliser;
use crate::domaine::selecteur::repond;
use crate::domaine::selecteur::sous_arbres;
use crate::domaine::sortie::Arret;
use crate::domaine::sortie::Issue;
use crate::domaine::sortie::echapper;
use crate::domaine::sortie::echec;
use crate::domaine::sortie::formater;

/// Le pas de la sonde du document vide et des reprises de `--attendre`.
pub const SONDE: Duree = Duree(100);

/// La plus longue sonde d'un document vide, sans `--attendre` plus long.
pub const DOCUMENT_VIDE_MAX: Duree = Duree(2_000);

/// Le plus long délai de la réponse de W (`SendMessageTimeoutW`, `WM_NULL`, `SMTO_ABORTIFHUNG`).
pub const REPONSE_MAX: Duree = Duree(2_000);

/// Les délais de l'automatisation : la connexion à un fournisseur, puis chaque transaction.
pub const DELAIS: DelaisUia = DelaisUia {
    connexion: Duree(2_000),
    transaction: Duree(5_000),
};

const FOCUS_HORS: &str = "focus hors de la fenêtre visée";
const MOT_DE_PASSE: &str = "valeur non rendue : champ de mot de passe";

/// Une lecture, telle que l'analyse la rend.
#[derive(Clone, Debug, PartialEq)]
pub enum Lecture {
    Focus {
        cible: Cible,
        selecteur: Selecteur,
        attendre: Option<u32>,
    },
    Arbre {
        cible: Cible,
        max: u32,
        dans: Option<String>,
        attendre: Option<u32>,
    },
    Trouver {
        cible: Cible,
        selecteur: Selecteur,
        attendre: Option<u32>,
    },
    Valeur {
        cible: Cible,
        selecteur: Selecteur,
        egale: Option<String>,
        attendre: Option<u32>,
    },
    Defilables(Cible),
}

/// Fait la lecture `l`, de la fenêtre retenue à sa sortie ; le journal nomme le processus de W.
pub(crate) fn lire(l: &Lecture, s: &mut Suivi, b: &mut dyn Bureau) -> Result<Issue, Arret> {
    match l {
        Lecture::Focus {
            cible,
            selecteur,
            attendre,
        } => focus(cible, selecteur, *attendre, s, b),
        Lecture::Arbre {
            cible,
            max,
            dans,
            attendre,
        } => lire_et_montrer_l_arbre(cible, *max, dans.as_deref(), *attendre, s, b),
        Lecture::Trouver {
            cible,
            selecteur,
            attendre,
        } => trouver(cible, selecteur, *attendre, s, b),
        Lecture::Valeur {
            cible,
            selecteur,
            egale,
            attendre,
        } => valeur(cible, selecteur, egale.as_deref(), *attendre, s, b),
        Lecture::Defilables(cible) => defilables(cible, s, b),
    }
}

/// La réponse de W (3, « la fenêtre ne répond pas »), puis l'ouverture de l'automatisation avec
/// `DELAIS`. Sans la réponse, l'automatisation d'un hôte figé pourrait rendre un arbre partiel, lu
/// par le proxy des fenêtres.
pub(crate) fn ouvrir(w: IdFenetre, b: &mut dyn Bureau) -> Result<(), Arret> {
    if !b.repond(w, REPONSE_MAX) {
        return Err(echec("la fenêtre ne répond pas"));
    }
    b.ouvrir_l_automatisation(DELAIS).map_err(|e| arret_uia(&e))
}

/// Les processus qu'une fenêtre de l'arbre lu peut avoir sans être écartée (ADR-0005, « Ce qu'on lit
/// reste dans la fenêtre retenue ») : P et celui de chaque fenêtre enfant de W, sans autre condition
/// (la retenue les a jugés) ; un autre processus, s'il est de l'arbre de P, à la retenue comme sur
/// `tous`, ni refusé ni KeePassXC.
pub(crate) fn admis<'a>(r: &'a Retenue, tous: &'a [Processus]) -> impl Fn(u32) -> bool + 'a {
    let actuel = arbre(&[r.processus.pid], tous);
    move |pid| {
        pid == r.processus.pid
            || r.fenetre.pids_enfants.contains(&pid)
            || (r.arbre.contains(&pid)
                && actuel.contains(&pid)
                && processus_de(pid, tous)
                    .is_some_and(|p| !processus_refuse(&p.nom) && !est_keepassxc(&p.nom)))
    }
}

/// L'arbre de `f`, borné par `admis`, relu toutes les `SONDE` tant qu'il est vide et que `fin` n'est
/// pas passée, puis tel quel. Toute lecture de l'arbre du domaine passe par elle. Un arbre mal formé
/// sort en 3 avant tout jugement, une erreur de l'automatisation par `arret_uia`.
pub(crate) fn lire_l_arbre(
    f: IdFenetre,
    fin: Moment,
    admis: &dyn Fn(u32) -> bool,
    b: &mut dyn Bureau,
) -> Result<Vec<ElementLu>, Arret> {
    let borne = Duree(fin.0.saturating_sub(b.maintenant().0));
    let mut dernier = Vec::new();
    let plein = sonder(b, SONDE, borne, |b: &mut dyn Bureau| {
        let mut lu = b.lire_l_arbre(f).map_err(|e| arret_uia(&e))?;
        verifier_la_forme(&lu)?;
        borner(&mut lu, admis);
        if document_vide(&lu) {
            dernier = lu;
            Ok(None)
        } else {
            Ok(Some(lu))
        }
    })?;
    Ok(plein.unwrap_or(dernier))
}

/// `essai` tout de suite, puis toutes les `SONDE` tant que `fin` n'est pas passée : `Err` arrête,
/// `Ok(Err(a))` se rejoue, et sort avec `a` à `fin` ; `Ok(Ok(v))` rend `v`. La dernière attente
/// s'arrête à `fin` : la reprise ne dure jamais plus que l'échéance, au temps d'un essai près.
pub(crate) fn attendre_que<T>(
    fin: Moment,
    b: &mut dyn Bureau,
    mut essai: impl FnMut(&mut dyn Bureau) -> Result<Result<T, Arret>, Arret>,
) -> Result<T, Arret> {
    loop {
        match essai(b)? {
            Ok(v) => return Ok(v),
            Err(a) if b.maintenant() >= fin => return Err(a),
            Err(_) => {
                let reste = fin.0.saturating_sub(b.maintenant().0);
                b.attendre(Duree(SONDE.0.min(reste)));
            }
        }
    }
}

/// La ligne de l'élément `i` ; s'il offre Value et n'est marqué ni en cache ni par `focus_marque`,
/// son marquage relu, puis, s'il ne l'est toujours pas, sa valeur. Un marquage ou une valeur qui ne
/// se lisent pas font échouer la lecture, par `arret_uia` : jamais un « pas un mot de passe » par
/// défaut.
pub(crate) fn ligne(
    arbre: &[ElementLu],
    i: usize,
    focus_marque: bool,
    dans: bool,
    rang: Option<usize>,
    b: &mut dyn Bureau,
) -> Result<String, Arret> {
    let e = &arbre[i];
    let mut marque = focus_marque;
    let mut valeur = None;
    if e.lecture_seule.is_some() && !e.motdepasse && !focus_marque {
        marque = b.relire_le_marquage(i).map_err(|e| arret_uia(&e))?;
        if !marque {
            valeur = Some(b.lire_la_valeur(i).map_err(|e| arret_uia(&e))?);
        }
    }
    Ok(formater(&ligne_d_element(
        arbre,
        i,
        valeur.as_deref(),
        marque,
        dans,
        rang,
    )))
}

/// La fenêtre retenue pour `cible`, et l'instantané des processus lu avec elle ; le journal nomme
/// son processus. `capture` la reprend.
pub(crate) fn retenir_la_fenetre(
    cible: &Cible,
    s: &mut Suivi,
    b: &mut dyn Bureau,
) -> Result<(Retenue, Vec<Processus>), Arret> {
    let (fenetres, tous) = lire_fenetres_et_processus(b)?;
    let r = retenir(cible, &fenetres, &tous)?;
    s.processus = Some(sans_exe(&r.processus.nom).to_string());
    Ok((r, tous))
}

/// Les deux fins d'une lecture commencée à `debut` (ADR-0006, « L'attente ») : celle de la sonde du
/// document vide, `debut + max(DOCUMENT_VIDE_MAX, --attendre)`, et celle des reprises,
/// `debut + --attendre`, `debut` sans `--attendre`. Les sommes saturent : une horloge au bout de sa
/// plage borne à sa fin, sans déborder.
fn echeances(debut: Moment, attendre: Option<u32>) -> (Moment, Moment) {
    let attente = u64::from(attendre.unwrap_or(0));
    (
        Moment(debut.0.saturating_add(attente.max(DOCUMENT_VIDE_MAX.0))),
        Moment(debut.0.saturating_add(attente)),
    )
}

/// `focus` : à chaque essai, le premier plan accepté (sinon 1, « focus hors de la fenêtre
/// visée »), l'automatisation ouverte au premier, l'arbre de la fenêtre au premier plan accepté,
/// borné sur l'instantané de ce premier plan, puis le focus. Il doit être d'un processus de l'arbre
/// retenu et un élément non écarté de l'arbre lu, sinon 1, sans nom ni valeur ; puis il doit
/// répondre au sélecteur (2). Son marquage dans le focus lu vaut celui du cache.
fn focus(
    cible: &Cible,
    sel: &Selecteur,
    attendre: Option<u32>,
    s: &mut Suivi,
    b: &mut dyn Bureau,
) -> Result<Issue, Arret> {
    let (r, _) = retenir_la_fenetre(cible, s, b)?;
    let (fin_sonde, fin) = echeances(b.maintenant(), attendre);
    let hors = || Arret::Refus(FOCUS_HORS.into());
    let mut ouverte = false;
    let lue = attendre_que(fin, b, |b: &mut dyn Bureau| {
        let Some((pp, tous)) = premier_plan_et_instantane(&r, b)? else {
            return Ok(Err(hors()));
        };
        if !ouverte {
            ouvrir(r.fenetre.id, b)?;
            ouverte = true;
        }
        let lu = lire_l_arbre(pp.id, fin_sonde, &admis(&r, &tous), b)?;
        let focus = b.lire_le_focus().map_err(|e| arret_uia(&e))?;
        let Some((i, marque)) = focus.and_then(|f| {
            f.indice
                .filter(|&i| r.arbre.contains(&f.pid) && lu.get(i).is_some_and(|e| !e.hors))
                .map(|i| (i, f.motdepasse))
        }) else {
            return Ok(Err(hors()));
        };
        if !repond(&lu, i, sel) {
            return Ok(Err(Arret::Introuvable(
                "l'élément focalisé ne répond pas au sélecteur".into(),
            )));
        }
        ligne(&lu, i, marque, true, None, b).map(Ok)
    })?;
    Ok(Issue::fait(vec![lue]))
}

/// `arbre` : les lignes de W et de tout ce qui n'est pas écarté, indentées de deux espaces par
/// niveau ; avec `--dans`, les sous-arbres de `sous_arbres`, chacun indenté depuis sa racine, et
/// aucun, 2. `--max` compte les lignes : un arbre coupé sort en 0, avec « arbre coupé : <max>
/// lignes sur <n> » sur la sortie d'erreur, et rien ne se lit des lignes coupées.
fn lire_et_montrer_l_arbre(
    cible: &Cible,
    max: u32,
    dans: Option<&str>,
    attendre: Option<u32>,
    s: &mut Suivi,
    b: &mut dyn Bureau,
) -> Result<Issue, Arret> {
    let (r, tous) = retenir_la_fenetre(cible, s, b)?;
    ouvrir(r.fenetre.id, b)?;
    let (fin_sonde, fin) = echeances(b.maintenant(), attendre);
    let admis = admis(&r, &tous);
    let (lu, racines) = attendre_que(fin, b, |b: &mut dyn Bureau| {
        let lu = lire_l_arbre(r.fenetre.id, fin_sonde, &admis, b)?;
        let Some(nom) = dans else {
            return Ok(Ok((lu, vec![0])));
        };
        let racines = sous_arbres(&lu, nom);
        if racines.is_empty() {
            return Ok(Err(Arret::Introuvable(format!(
                "aucun élément « {} » pour --dans",
                echapper(nom)
            ))));
        }
        Ok(Ok((lu, racines)))
    })?;
    let lu = &lu;
    let montres: Vec<(usize, usize)> = racines
        .iter()
        .flat_map(|&k| {
            let base = profondeur(lu, k);
            (k..lu.len())
                .filter(move |&j| !lu[j].hors && (j == k || ancetres(lu, j).contains(&k)))
                .map(move |j| (j, profondeur(lu, j) - base))
        })
        .collect();
    let max = usize::try_from(max).unwrap_or(usize::MAX);
    let mut lignes = Vec::new();
    for &(j, niveau) in montres.iter().take(max) {
        let texte = ligne(lu, j, false, false, None, b)?;
        lignes.push(format!("{}{texte}", "  ".repeat(niveau)));
    }
    if montres.len() > max {
        let avis = format!("arbre coupé : {max} lignes sur {}", montres.len());
        Ok(Issue::avis(lignes, avis))
    } else {
        Ok(Issue::fait(lignes))
    }
}

/// `trouver` : chaque candidat, avec `dans` et son rang ; avec `--rang`, le seul candidat de ce
/// rang. Aucun candidat, ou aucun au rang, 2.
fn trouver(
    cible: &Cible,
    sel: &Selecteur,
    attendre: Option<u32>,
    s: &mut Suivi,
    b: &mut dyn Bureau,
) -> Result<Issue, Arret> {
    let (r, tous) = retenir_la_fenetre(cible, s, b)?;
    ouvrir(r.fenetre.id, b)?;
    let (fin_sonde, fin) = echeances(b.maintenant(), attendre);
    let admis = admis(&r, &tous);
    let (lu, choisis) = attendre_que(fin, b, |b: &mut dyn Bureau| {
        let lu = lire_l_arbre(r.fenetre.id, fin_sonde, &admis, b)?;
        let rangs: Vec<(usize, usize)> = candidats(&lu, sel).into_iter().zip(1..).collect();
        let choisis = match sel.rang {
            None if !rangs.is_empty() => Ok(rangs),
            _ => choisir_un(&lu, sel).map(|i| rangs.into_iter().filter(|&(k, _)| k == i).collect()),
        };
        Ok(choisis.map(|c| (lu, c)))
    })?;
    let lignes = choisis
        .into_iter()
        .map(|(i, rang)| ligne(&lu, i, false, true, Some(rang), b))
        .collect::<Result<Vec<String>, Arret>>()?;
    Ok(Issue::fait(lignes))
}

/// `valeur` : la ligne du seul élément du sélecteur, sa valeur lue juste après son marquage relu ;
/// un élément marqué mot de passe, en cache ou relu, refuse (1), `--egale` compris, sans que sa
/// valeur se lise ; un élément qui n'offre pas Value, 3 ; avec `--egale`, une valeur qui diffère,
/// comparée après `normaliser` des deux côtés, 2. L'ambiguïté arrête tout de suite.
fn valeur(
    cible: &Cible,
    sel: &Selecteur,
    egale: Option<&str>,
    attendre: Option<u32>,
    s: &mut Suivi,
    b: &mut dyn Bureau,
) -> Result<Issue, Arret> {
    let (r, tous) = retenir_la_fenetre(cible, s, b)?;
    ouvrir(r.fenetre.id, b)?;
    let (fin_sonde, fin) = echeances(b.maintenant(), attendre);
    let admis = admis(&r, &tous);
    let mot_de_passe = || Arret::Refus(MOT_DE_PASSE.into());
    let lue = attendre_que(fin, b, |b: &mut dyn Bureau| {
        let lu = lire_l_arbre(r.fenetre.id, fin_sonde, &admis, b)?;
        let i = match choisir_un(&lu, sel) {
            Ok(i) => i,
            Err(a) if sel.rang.is_none() && !candidats(&lu, sel).is_empty() => return Err(a),
            Err(a) => return Ok(Err(a)),
        };
        let e = &lu[i];
        if e.motdepasse {
            return Err(mot_de_passe());
        }
        if e.lecture_seule.is_none() {
            return Err(echec("l'élément n'offre pas le motif Value"));
        }
        if b.relire_le_marquage(i).map_err(|e| arret_uia(&e))? {
            return Err(mot_de_passe());
        }
        let v = b.lire_la_valeur(i).map_err(|e| arret_uia(&e))?;
        if let Some(t) = egale
            && normaliser(&v) != normaliser(t)
        {
            return Ok(Err(Arret::Introuvable(format!(
                "la valeur diffère de « {} »",
                echapper(t)
            ))));
        }
        Ok(Ok(formater(&ligne_d_element(
            &lu,
            i,
            Some(&v),
            false,
            true,
            None,
        ))))
    })?;
    Ok(Issue::fait(vec![lue]))
}

/// `defilables` : la ligne, avec `dans`, de chaque élément non écarté qui défile dans un sens au
/// moins, W exclue, comme des candidats du sélecteur : `defiler` ne la désignerait pas.
fn defilables(cible: &Cible, s: &mut Suivi, b: &mut dyn Bureau) -> Result<Issue, Arret> {
    let (r, tous) = retenir_la_fenetre(cible, s, b)?;
    ouvrir(r.fenetre.id, b)?;
    let (fin_sonde, _) = echeances(b.maintenant(), None);
    let lu = lire_l_arbre(r.fenetre.id, fin_sonde, &admis(&r, &tous), b)?;
    let lignes = (1..lu.len())
        .filter(|&i| !lu[i].hors && lu[i].defile.is_some_and(|d| d.vertical || d.horizontal))
        .map(|i| ligne(&lu, i, false, true, None, b))
        .collect::<Result<Vec<String>, Arret>>()?;
    Ok(Issue::fait(lignes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domaine::bureau::ErreurUia;
    use crate::domaine::bureau::FocusLu;
    use crate::domaine::element::Defile;
    use crate::domaine::element::FENETRE;
    use crate::domaine::element::UIA_DELAI;
    use crate::domaine::element::UIA_DISPARU;
    use crate::domaine::element::essai::arbre_d_essai;
    use crate::domaine::element::essai::e;
    use crate::domaine::element::essai::vide;
    use crate::domaine::faux::AppelFaux;
    use crate::domaine::faux::FauxBureau;
    use crate::domaine::fenetre::FenetreLue;
    use crate::domaine::fenetre::IdFenetre;
    use crate::domaine::fenetre::Retenue;
    use crate::domaine::fenetre::essai::f;
    use crate::domaine::fenetre::essai::p;
    use crate::domaine::fenetre::essai::pp;
    use crate::domaine::gestes::essai::appele;
    use crate::domaine::gestes::essai::aucun_geste;
    use crate::domaine::gestes::essai::compte;
    use crate::domaine::gestes::essai::ecoule;
    use crate::domaine::gestes::essai::possedee;
    use crate::domaine::gestes::essai::x;
    use crate::domaine::sortie::Code;
    use std::collections::BTreeMap;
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

    /// Le nombre de lectures de l'arbre.
    fn arbres_lus(b: &FauxBureau) -> usize {
        b.appels
            .iter()
            .filter(|a| matches!(a, AppelFaux::LireArbre(_)))
            .count()
    }

    /// Les indices dont la valeur a été lue, dans l'ordre.
    fn valeurs_lues(b: &FauxBureau) -> Vec<usize> {
        b.appels
            .iter()
            .filter_map(|a| match a {
                AppelFaux::LireValeur(i) => Some(*i),
                _ => None,
            })
            .collect()
    }

    /// Le focus du processus 100 sur l'élément `indice`, non marqué.
    fn focus_sur(indice: usize) -> Result<Option<FocusLu>, ErreurUia> {
        Ok(Some(FocusLu {
            pid: 100,
            motdepasse: false,
            indice: Some(indice),
        }))
    }

    /// Une erreur de l'automatisation, de ce code et de ce texte.
    fn erreur(code: u32, texte: &str) -> ErreurUia {
        ErreurUia {
            code,
            texte: texte.into(),
        }
    }

    #[test]
    fn arbre_rend_les_lignes_indentees() {
        let mut b = FauxBureau::avec_appli();
        let i = x(&mut b, "arbre --fenetre appli-essai");
        assert_eq!(i.code, Code::Fait);
        assert_eq!(i.sortie.len(), 19);
        assert_eq!(i.sortie[0], "[Window] <Appli d'essai>");
        assert_eq!(i.sortie[1], "  [Pane]");
        assert_eq!(i.sortie[2], "    [Document] <Appli d'essai>");
        assert_eq!(i.sortie[3], "      [Button] <Départ> id=depart");
        assert_eq!(i.sortie[4], "      [Edit] <Champ> id=champ valeur=bonjour");
        assert_eq!(
            i.sortie[5],
            "      [Edit] <Mot de passe> id=motdepasse motdepasse=oui"
        );
        assert_eq!(
            i.sortie[16],
            "          [CheckBox] <Option interne> id=option-interne etat=decoche"
        );
        assert_eq!(i.erreur, None);
    }

    // Seul le champ 4, qui offre Value sans être marqué, voit sa valeur lue : ni le mot de passe 5,
    // ni un élément qui n'offre pas Value.
    #[test]
    fn arbre_ne_lit_jamais_la_valeur_d_un_mot_de_passe() {
        let mut b = FauxBureau::avec_appli();
        assert_eq!(x(&mut b, "arbre --fenetre appli-essai").code, Code::Fait);
        assert_eq!(valeurs_lues(&b), vec![4]);
        assert!(!appele(&b, |a| matches!(a, AppelFaux::RelireMarquage(5))));
    }

    #[test]
    fn arbre_coupe_le_dit_sur_la_sortie_d_erreur() {
        let mut b = FauxBureau::avec_appli();
        let i = x(&mut b, "arbre --fenetre appli-essai --max 3");
        assert_eq!(i.code, Code::Fait);
        assert_eq!(i.sortie.len(), 3);
        assert_eq!(i.erreur.as_deref(), Some("arbre coupé : 3 lignes sur 19"));
        // Rien ne se lit au-delà de la 3e ligne : ni le marquage ni la valeur du champ 4.
        assert!(valeurs_lues(&b).is_empty());
        assert!(!appele(&b, |a| matches!(a, AppelFaux::RelireMarquage(_))));
        let mut b = FauxBureau::avec_appli();
        let i = x(&mut b, "arbre --fenetre appli-essai --max 19");
        assert_eq!((i.code, i.sortie.len(), i.erreur), (Code::Fait, 19, None));
        let mut b = FauxBureau::avec_appli();
        let i = x(&mut b, "arbre --fenetre appli-essai --max 18");
        assert_eq!(i.sortie.len(), 18);
        assert_eq!(i.erreur.as_deref(), Some("arbre coupé : 18 lignes sur 19"));
    }

    #[test]
    fn arbre_ecarte_une_fenetre_possedee_d_un_autre_processus() {
        let mut b = FauxBureau::avec_appli();
        possedee(&mut b);
        let i = x(&mut b, "arbre --fenetre appli-essai");
        assert_eq!(i.code, Code::Fait);
        assert_eq!(i.sortie.len(), 19);
        assert!(
            i.sortie
                .iter()
                .all(|l| !l.contains("Invite") && !l.contains("Secret") && !l.contains("OK"))
        );
        assert!(!appele(&b, |a| matches!(
            a,
            AppelFaux::LireValeur(20) | AppelFaux::RelireMarquage(20)
        )));
        let mut b = FauxBureau::avec_appli();
        possedee(&mut b);
        assert_eq!(
            x(&mut b, "trouver --fenetre appli-essai --id secret"),
            introuvable("aucun élément ne répond au sélecteur")
        );
        // Le témoin : une fenêtre fille de W, d'un processus que W porte parmi ses enfants, comme le
        // contenu d'un cadre du Store, reste.
        let mut b = FauxBureau::avec_appli();
        possedee(&mut b);
        b.fenetres[0].pids_enfants = vec![400];
        b.processus.push(p(400, 0, "contenu.exe", Some(7)));
        for a in &mut b.arbres {
            a.push(ElementLu {
                fenetre: true,
                pid: 400,
                ..e(Some(1), FENETRE, "Contenu")
            });
        }
        let i = x(&mut b, "arbre --fenetre appli-essai");
        assert_eq!(i.sortie.len(), 20);
        assert_eq!(i.sortie[19].trim(), "[Window] <Contenu>");
    }

    #[test]
    fn admis_suit_la_regle_d_accepte() {
        let tous = vec![
            p(60, 1, "KeePassXC.exe", Some(5)),
            p(61, 60, "aide.exe", Some(6)),
            p(62, 60, "KeePassXC.exe", Some(6)),
            p(63, 60, "CredentialUIBroker.exe", Some(6)),
            p(64, 60, "aide.exe", Some(9)),
            // 65 était un fils de P à la retenue ; son PID a été repris depuis.
            p(65, 0, "aide.exe", Some(9)),
            p(300, 0, "autre.exe", Some(1)),
            p(400, 0, "contenu.exe", Some(1)),
        ];
        let r = Retenue {
            fenetre: FenetreLue {
                pids_enfants: vec![400],
                ..f(7, 60, "Base.kdbx - KeePassXC")
            },
            processus: tous[0].clone(),
            arbre: [60, 61, 62, 63, 65].into(),
        };
        let admis = admis(&r, &tous);
        assert!(admis(60) && admis(400) && admis(61));
        for pid in [62, 63, 64, 65, 300] {
            assert!(!admis(pid), "{pid}");
        }
    }

    #[test]
    fn arbre_dans_un_groupe() {
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(&mut b, "arbre --fenetre appli-essai --dans Options").sortie,
            vec![
                "[Group] <Options>",
                "  [CheckBox] <Option externe> id=option-externe etat=decoche",
                "  [Group] <Options>",
                "    [CheckBox] <Option interne> id=option-interne etat=decoche",
            ]
        );
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(&mut b, "arbre --fenetre appli-essai --dans Rien"),
            introuvable("aucun élément « Rien » pour --dans")
        );
    }

    #[test]
    fn lecture_sonde_un_document_vide() {
        let mut b = FauxBureau::avec_appli();
        b.arbres = VecDeque::from([vide(), vide(), arbre_d_essai()]);
        let i = x(&mut b, "arbre --fenetre appli-essai");
        assert_eq!((i.code, i.sortie.len()), (Code::Fait, 19));
        assert_eq!(compte(&b, &AppelFaux::LireArbre(IdFenetre(1))), 3);
        assert_eq!(ecoule(&b), 200);
    }

    #[test]
    fn document_vide_rend_ce_qu_il_a_apres_2_s() {
        let mut b = FauxBureau::avec_appli();
        b.arbres = VecDeque::from([vide()]);
        assert_eq!(
            x(&mut b, "arbre --fenetre appli-essai"),
            Issue::fait(vec![
                "[Window] <Appli d'essai>".into(),
                "  [Pane]".into(),
                "    [Document]".into(),
            ])
        );
        assert_eq!((arbres_lus(&b), ecoule(&b)), (21, 2000));
        let mut b = FauxBureau::avec_appli();
        b.arbres = VecDeque::from([vide()]);
        assert_eq!(
            x(&mut b, "arbre --fenetre appli-essai --attendre 3000").code,
            Code::Fait
        );
        assert_eq!((arbres_lus(&b), ecoule(&b)), (31, 3000));
        // La sonde ne dépasse pas une échéance qui n'est pas un multiple de son pas : 21 lectures
        // jusqu'à 2 000 ms, puis la dernière à 2 050 ms.
        let mut b = FauxBureau::avec_appli();
        b.arbres = VecDeque::from([vide()]);
        assert_eq!(
            x(&mut b, "arbre --fenetre appli-essai --attendre 2050").code,
            Code::Fait
        );
        assert_eq!((arbres_lus(&b), ecoule(&b)), (22, 2050));
    }

    #[test]
    fn trouver_sur_un_document_vide_tient_sa_borne() {
        let aucun = introuvable("aucun élément ne répond au sélecteur");
        let mut b = FauxBureau::avec_appli();
        b.arbres = VecDeque::from([vide()]);
        assert_eq!(
            x(
                &mut b,
                "trouver --fenetre appli-essai --nom Départ --attendre 3000"
            ),
            aucun
        );
        assert_eq!((arbres_lus(&b), ecoule(&b)), (31, 3000));
        let mut b = FauxBureau::avec_appli();
        b.arbres = VecDeque::from([vide()]);
        assert_eq!(
            x(&mut b, "trouver --fenetre appli-essai --nom Départ"),
            aucun
        );
        assert_eq!((arbres_lus(&b), ecoule(&b)), (21, 2000));
        // La sonde décide : l'attente plus courte que 2 s ne l'abrège pas.
        let mut b = FauxBureau::avec_appli();
        b.arbres = VecDeque::from([vide()]);
        assert_eq!(
            x(
                &mut b,
                "valeur --fenetre appli-essai --id champ --attendre 500"
            ),
            aucun
        );
        assert_eq!(ecoule(&b), 2000);
    }

    #[test]
    fn hote_qui_ne_repond_pas_sort_en_3() {
        let mut b = FauxBureau::avec_appli();
        b.repond = false;
        assert_eq!(
            x(&mut b, "arbre --fenetre appli-essai"),
            echoue("la fenêtre ne répond pas")
        );
        assert_eq!(compte(&b, &AppelFaux::Repond(IdFenetre(1), Duree(2000))), 1);
        assert!(!appele(&b, |a| matches!(
            a,
            AppelFaux::OuvrirUia(_) | AppelFaux::LireArbre(_)
        )));
    }

    #[test]
    fn ouverture_porte_les_delais() {
        let mut b = FauxBureau::avec_appli();
        assert_eq!(x(&mut b, "arbre --fenetre appli-essai").code, Code::Fait);
        let ouverture = AppelFaux::OuvrirUia(DelaisUia {
            connexion: Duree(2000),
            transaction: Duree(5000),
        });
        assert_eq!(compte(&b, &ouverture), 1);
        let rang = |quoi: &AppelFaux| b.appels.iter().position(|a| a == quoi);
        let reponse = rang(&AppelFaux::Repond(IdFenetre(1), Duree(2000)));
        let ouvert = rang(&ouverture);
        let lu = rang(&AppelFaux::LireArbre(IdFenetre(1)));
        assert!(reponse.is_some() && reponse < ouvert && ouvert < lu);
    }

    #[test]
    fn delai_et_erreur_de_l_automatisation() {
        let delai = echoue("délai de l'automatisation dépassé");
        let e_fail = || erreur(0x8000_4005, "ElementFromHandleBuildCache : E_FAIL");
        let mut b = FauxBureau::avec_appli();
        b.erreur_arbre = Some(erreur(
            UIA_DELAI,
            "ElementFromHandleBuildCache : 0x80131505",
        ));
        assert_eq!(x(&mut b, "arbre --fenetre appli-essai"), delai);
        let mut b = FauxBureau::avec_appli();
        b.erreur_arbre = Some(e_fail());
        assert_eq!(
            x(&mut b, "arbre --fenetre appli-essai"),
            echoue("ElementFromHandleBuildCache : E_FAIL")
        );
        let mut b = FauxBureau::avec_appli();
        b.erreur_ouverture = Some(e_fail());
        assert_eq!(
            x(&mut b, "trouver --fenetre appli-essai"),
            echoue("ElementFromHandleBuildCache : E_FAIL")
        );
        assert!(!appele(&b, |a| matches!(a, AppelFaux::LireArbre(_))));
        // Le focus qui ne se lit pas fait échouer `focus` : jamais un focus absent par défaut.
        let mut b = FauxBureau::avec_appli();
        b.focus = VecDeque::from([Err(erreur(UIA_DELAI, "GetFocusedElement : 0x80131505"))]);
        assert_eq!(x(&mut b, "focus --fenetre appli-essai"), delai);
    }

    // Chaque lecture, sur ses chemins de succès, de refus, de reprise et d'erreur.
    #[test]
    fn lectures_n_activent_rien() {
        let tel_quel: fn(&mut FauxBureau) = |_| {};
        let autre_premier_plan: fn(&mut FauxBureau) = |b| {
            b.processus.push(p(300, 0, "autre.exe", Some(1)));
            b.premier_plan = Some(pp(9, 300, Vec::new()));
        };
        let arbre_illisible: fn(&mut FauxBureau) = |b| {
            b.erreur_arbre = Some(erreur(
                UIA_DELAI,
                "ElementFromHandleBuildCache : 0x80131505",
            ));
        };
        let valeur_illisible: fn(&mut FauxBureau) = |b| {
            b.erreur_valeur = Some(erreur(UIA_DISPARU, "CurrentValue : 0x80040201"));
        };
        let muet: fn(&mut FauxBureau) = |b| b.repond = false;
        let mut cas = Vec::new();
        for s in [
            "focus",
            "focus --id depart --attendre 300",
            "arbre",
            "arbre --dans Rien --attendre 300",
            "trouver --nom Départ",
            "trouver --id champ",
            "trouver --nom Rien --attendre 300",
            "valeur --id champ",
            "valeur --id champ --egale autre --attendre 300",
            "valeur --id motdepasse",
            "valeur --id depart",
            "defilables",
        ] {
            for reglage in [tel_quel, arbre_illisible, valeur_illisible, muet] {
                cas.push((s, reglage));
            }
        }
        cas.push(("focus --attendre 300", autre_premier_plan));
        for (s, reglage) in cas {
            let mut b = FauxBureau::avec_appli();
            reglage(&mut b);
            x(&mut b, &format!("{s} --fenetre appli-essai"));
            assert!(aucun_geste(&b), "{s}");
            assert!(
                !appele(&b, |a| matches!(
                    a,
                    AppelFaux::PrendreVerrou(_)
                        | AppelFaux::EtatSession
                        | AppelFaux::Niveau(_)
                        | AppelFaux::TouchesEnfoncees
                        | AppelFaux::Agir(..)
                )),
                "{s}"
            );
        }
    }

    #[test]
    fn focus_rend_l_element_focalise() {
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(&mut b, "focus --fenetre appli-essai"),
            Issue::fait(vec!["[Edit] <Champ> id=champ valeur=bonjour".into()])
        );
        // La ligne porte `dans` : un bouton du groupe « Couleur ».
        let mut b = FauxBureau::avec_appli();
        b.focus = VecDeque::from([focus_sur(8)]);
        assert_eq!(
            x(&mut b, "focus --fenetre appli-essai"),
            Issue::fait(vec![
                "[RadioButton] <Toutes> id=couleur-toutes etat=choisi dans=Couleur".into()
            ])
        );
    }

    #[test]
    fn focus_sur_un_mot_de_passe_ne_lit_pas_la_valeur() {
        let mut b = FauxBureau::avec_appli();
        b.focus = VecDeque::from([Ok(Some(FocusLu {
            pid: 100,
            motdepasse: true,
            indice: Some(5),
        }))]);
        assert_eq!(
            x(&mut b, "focus --fenetre appli-essai"),
            Issue::fait(vec![
                "[Edit] <Mot de passe> id=motdepasse motdepasse=oui".into()
            ])
        );
        assert!(valeurs_lues(&b).is_empty());
    }

    // Le champ 4, que le cache ne marque pas, est marqué dans le focus lu : sa valeur ne se lit pas.
    #[test]
    fn focus_marque_au_moment_du_focus() {
        let mut b = FauxBureau::avec_appli();
        b.focus = VecDeque::from([Ok(Some(FocusLu {
            pid: 100,
            motdepasse: true,
            indice: Some(4),
        }))]);
        let i = x(&mut b, "focus --fenetre appli-essai");
        assert_eq!(
            i,
            Issue::fait(vec!["[Edit] <Champ> id=champ motdepasse=oui".into()])
        );
        assert!(!i.sortie[0].contains("valeur=") && !i.sortie[0].contains("bonjour"));
        assert!(valeurs_lues(&b).is_empty());
    }

    #[test]
    fn focus_hors_de_la_fenetre_visee_sort_en_1() {
        let hors = refus("focus hors de la fenêtre visée");
        // Le premier plan à une autre fenêtre : rien de l'automatisation ne se lit.
        let mut b = FauxBureau::avec_appli();
        b.processus.push(p(300, 0, "autre.exe", Some(1)));
        b.premier_plan = Some(pp(9, 300, Vec::new()));
        assert_eq!(x(&mut b, "focus --fenetre appli-essai"), hors);
        assert!(!appele(&b, |a| matches!(
            a,
            AppelFaux::OuvrirUia(_) | AppelFaux::LireArbre(_) | AppelFaux::LireFocus
        )));
        let focus_lu = |focus: Result<Option<FocusLu>, ErreurUia>| {
            let mut b = FauxBureau::avec_appli();
            possedee(&mut b);
            b.focus = VecDeque::from([focus]);
            x(&mut b, "focus --fenetre appli-essai")
        };
        // Le focus d'un processus hors de l'arbre retenu.
        let autre = Ok(Some(FocusLu {
            pid: 999,
            motdepasse: false,
            indice: Some(4),
        }));
        assert_eq!(focus_lu(autre), hors);
        // Un focus qui n'est pas un élément de l'arbre lu, ou aucun focus.
        let sans_indice = Ok(Some(FocusLu {
            pid: 100,
            motdepasse: false,
            indice: None,
        }));
        assert_eq!(focus_lu(sans_indice), hors);
        assert_eq!(focus_lu(Ok(None)), hors);
        // Un élément écarté, ou un indice hors de l'arbre lu.
        assert_eq!(focus_lu(focus_sur(20)), hors);
        assert_eq!(focus_lu(focus_sur(99)), hors);
        // Le témoin : un élément de W, sur le même faux.
        assert_eq!(focus_lu(focus_sur(3)).code, Code::Fait);
    }

    // La limite que dit ADR-0005 : le contenu du cadre d'une application du Store, d'un processus
    // que W porte parmi ses enfants mais hors de l'arbre de P, se lit par `trouver`, et `focus` le
    // refuse. Changer cette règle est un choix voulu, qui fait échouer ce test.
    #[test]
    fn focus_refuse_le_contenu_d_un_cadre_du_store() {
        let cadre = || {
            let mut b = FauxBureau::avec_appli();
            b.fenetres[0].pids_enfants = vec![400];
            b.processus.push(p(400, 0, "contenu.exe", Some(7)));
            for a in &mut b.arbres {
                a.push(ElementLu {
                    fenetre: true,
                    pid: 400,
                    ..e(Some(1), FENETRE, "Contenu")
                });
                let i = a.len() - 1;
                a.push(ElementLu {
                    pid: 400,
                    ..e(Some(i), 50_000, "Calc")
                });
            }
            b
        };
        let mut b = cadre();
        assert_eq!(
            x(&mut b, "trouver --fenetre appli-essai --nom Calc"),
            Issue::fait(vec!["[Button] <Calc> rang=1".into()])
        );
        let mut b = cadre();
        let calc = b.arbres[0].len() - 1;
        b.focus = VecDeque::from([Ok(Some(FocusLu {
            pid: 400,
            motdepasse: false,
            indice: Some(calc),
        }))]);
        assert_eq!(
            x(&mut b, "focus --fenetre appli-essai"),
            refus("focus hors de la fenêtre visée")
        );
        // Le refus vient du focus lu, non du premier plan.
        assert!(appele(&b, |a| matches!(a, AppelFaux::LireFocus)));
    }

    #[test]
    fn focus_lit_l_arbre_du_dialogue_accepte() {
        let mut b = FauxBureau::avec_appli();
        b.premier_plan = Some(pp(2, 100, vec![IdFenetre(1)]));
        assert_eq!(x(&mut b, "focus --fenetre appli-essai").code, Code::Fait);
        assert_eq!(compte(&b, &AppelFaux::LireArbre(IdFenetre(2))), 1);
        assert_eq!(compte(&b, &AppelFaux::LireArbre(IdFenetre(1))), 0);
        // La réponse se demande à W, que le dialogue a pour propriétaire.
        assert_eq!(compte(&b, &AppelFaux::Repond(IdFenetre(1), Duree(2000))), 1);
    }

    #[test]
    fn focus_avec_selecteur_et_attente() {
        let ne_repond_pas = introuvable("l'élément focalisé ne répond pas au sélecteur");
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(&mut b, "focus --fenetre appli-essai --id depart"),
            ne_repond_pas
        );
        let mut b = FauxBureau::avec_appli();
        b.focus = VecDeque::from([focus_sur(4), focus_sur(4), focus_sur(4), focus_sur(3)]);
        assert_eq!(
            x(
                &mut b,
                "focus --fenetre appli-essai --id depart --attendre 1000"
            ),
            Issue::fait(vec!["[Button] <Départ> id=depart".into()])
        );
        assert_eq!(ecoule(&b), 300);
        // L'automatisation ne s'ouvre qu'une fois, la réponse de W ne se demande qu'une fois.
        assert_eq!(
            b.appels
                .iter()
                .filter(|a| matches!(a, AppelFaux::OuvrirUia(_) | AppelFaux::Repond(..)))
                .count(),
            2
        );
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(
                &mut b,
                "focus --fenetre appli-essai --id depart --attendre 300"
            ),
            ne_repond_pas
        );
        assert_eq!(ecoule(&b), 300);
    }

    #[test]
    fn focus_refuse_le_rang() {
        let incompatibles = usage("options incompatibles : --rang <RANG>");
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(&mut b, "focus --fenetre appli-essai --rang 1"),
            incompatibles
        );
        let mut b = FauxBureau::avec_appli();
        b.journal_ferme = true;
        assert_eq!(
            x(&mut b, "focus --fenetre appli-essai --rang 1"),
            incompatibles
        );
    }

    #[test]
    fn trouver_liste_les_candidats_avec_leur_rang() {
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(&mut b, "trouver --fenetre appli-essai --nom Toutes").sortie,
            vec![
                "[RadioButton] <Toutes> id=couleur-toutes etat=choisi dans=Couleur rang=1",
                "[RadioButton] <Toutes> id=taille-toutes etat=choisi dans=Taille rang=2",
                "[RadioButton] <Toutes> id=forme-toutes etat=choisi dans=Forme rang=3",
            ]
        );
    }

    #[test]
    fn trouver_rang_rien_et_tout() {
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(
                &mut b,
                "trouver --fenetre appli-essai --nom Toutes --rang 2"
            ),
            Issue::fait(vec![
                "[RadioButton] <Toutes> id=taille-toutes etat=choisi dans=Taille rang=2".into()
            ])
        );
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(
                &mut b,
                "trouver --fenetre appli-essai --nom Toutes --rang 4"
            ),
            introuvable("aucun élément au rang 4 : 3 candidats")
        );
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(&mut b, "trouver --fenetre appli-essai --nom Rien"),
            introuvable("aucun élément ne répond au sélecteur")
        );
        let mut b = FauxBureau::avec_appli();
        let tout = x(&mut b, "trouver --fenetre appli-essai");
        assert_eq!(tout.sortie.len(), 18);
        assert_eq!(tout.sortie[0], "[Pane] rang=1");
        assert_eq!(tout.sortie[17], "[Text] <Lignes> id=titre-defilee rang=18");
    }

    #[test]
    fn trouver_un_mot_de_passe_ne_lit_pas_la_valeur() {
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(&mut b, "trouver --fenetre appli-essai --id motdepasse"),
            Issue::fait(vec![
                "[Edit] <Mot de passe> id=motdepasse motdepasse=oui rang=1".into()
            ])
        );
        assert!(valeurs_lues(&b).is_empty());
    }

    #[test]
    fn trouver_attend_un_element_qui_arrive() {
        let a = arbre_d_essai();
        let mut arrive = a.clone();
        arrive.push(e(Some(2), 50_000, "Arrivé"));
        let mut b = FauxBureau::avec_appli();
        b.arbres = VecDeque::from([a.clone(), a.clone(), a, arrive]);
        assert_eq!(
            x(
                &mut b,
                "trouver --fenetre appli-essai --nom Arrivé --attendre 1000"
            ),
            Issue::fait(vec!["[Button] <Arrivé> rang=1".into()])
        );
        assert_eq!(ecoule(&b), 300);
    }

    #[test]
    fn ambiguite_ne_s_attend_pas() {
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(
                &mut b,
                "valeur --fenetre appli-essai --nom Toutes --attendre 1000"
            ),
            introuvable("plusieurs éléments répondent au sélecteur : 3 ; --rang départage")
        );
        assert_eq!((arbres_lus(&b), ecoule(&b)), (1, 0));
    }

    // L'échéance des reprises se compte depuis la première lecture, et la dernière attente s'arrête
    // à elle : une attente de 50 ms rejoue une fois, 50 ms après, et `--attendre 0` ne rejoue rien.
    #[test]
    fn attente_courte_rejoue_une_fois() {
        let mut b = FauxBureau::avec_appli();
        let i = x(
            &mut b,
            "trouver --fenetre appli-essai --nom Rien --attendre 50",
        );
        assert_eq!(i.code, Code::Introuvable);
        assert_eq!((arbres_lus(&b), ecoule(&b)), (2, 50));
        let mut b = FauxBureau::avec_appli();
        let i = x(
            &mut b,
            "trouver --fenetre appli-essai --nom Rien --attendre 0",
        );
        assert_eq!(i.code, Code::Introuvable);
        assert_eq!((arbres_lus(&b), ecoule(&b)), (1, 0));
    }

    #[test]
    fn valeur_rend_la_ligne_de_l_element() {
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(&mut b, "valeur --fenetre appli-essai --id champ"),
            Issue::fait(vec!["[Edit] <Champ> id=champ valeur=bonjour".into()])
        );
        // La ligne porte `dans` : un champ (19) du groupe « Options ».
        let mut b = FauxBureau::avec_appli();
        for a in &mut b.arbres {
            a.push(ElementLu {
                id: "note".into(),
                lecture_seule: Some(false),
                ..e(Some(13), 50_004, "Note")
            });
        }
        b.valeurs.insert(19, VecDeque::from(["x".to_string()]));
        assert_eq!(
            x(&mut b, "valeur --fenetre appli-essai --id note"),
            Issue::fait(vec!["[Edit] <Note> id=note valeur=x dans=Options".into()])
        );
    }

    #[test]
    fn valeur_refuse_un_mot_de_passe_meme_avec_egale() {
        for s in [
            "valeur --fenetre appli-essai --id motdepasse",
            "valeur --fenetre appli-essai --id motdepasse --egale x",
        ] {
            let mut b = FauxBureau::avec_appli();
            b.valeurs.insert(5, VecDeque::from(["x".to_string()]));
            assert_eq!(
                x(&mut b, s),
                refus("valeur non rendue : champ de mot de passe"),
                "{s}"
            );
            assert!(valeurs_lues(&b).is_empty(), "{s}");
        }
    }

    #[test]
    fn valeur_marquee_a_la_lecture_n_est_pas_rendue() {
        for s in [
            "valeur --fenetre appli-essai --id champ",
            "valeur --fenetre appli-essai --id champ --egale bonjour",
        ] {
            let mut b = FauxBureau::avec_appli();
            b.masquees.insert(4);
            assert_eq!(
                x(&mut b, s),
                refus("valeur non rendue : champ de mot de passe"),
                "{s}"
            );
            assert_eq!(compte(&b, &AppelFaux::RelireMarquage(4)), 1, "{s}");
            assert!(valeurs_lues(&b).is_empty(), "{s}");
        }
        let mut b = FauxBureau::avec_appli();
        b.masquees.insert(4);
        let i = x(&mut b, "arbre --fenetre appli-essai");
        assert_eq!(i.sortie[4], "      [Edit] <Champ> id=champ motdepasse=oui");
        assert!(valeurs_lues(&b).is_empty());
    }

    #[test]
    fn chaque_valeur_suit_son_marquage() {
        for s in ["arbre", "trouver --id champ", "valeur --id champ", "focus"] {
            let mut b = FauxBureau::avec_appli();
            assert_eq!(
                x(&mut b, &format!("{s} --fenetre appli-essai")).code,
                Code::Fait
            );
            let lectures: Vec<usize> = (0..b.appels.len())
                .filter(|&k| matches!(b.appels[k], AppelFaux::LireValeur(_)))
                .collect();
            assert!(!lectures.is_empty(), "{s}");
            for k in lectures {
                let AppelFaux::LireValeur(i) = b.appels[k] else {
                    unreachable!()
                };
                assert_eq!(b.appels[k - 1], AppelFaux::RelireMarquage(i), "{s}");
            }
        }
    }

    #[test]
    fn valeur_illisible_fait_echouer_la_lecture() {
        let delai = echoue("délai de l'automatisation dépassé");
        for s in ["valeur --id champ", "arbre", "focus", "trouver --id champ"] {
            let mut b = FauxBureau::avec_appli();
            b.erreur_valeur = Some(erreur(UIA_DELAI, "CurrentValue : 0x80131505"));
            assert_eq!(
                x(&mut b, &format!("{s} --fenetre appli-essai")),
                delai,
                "{s}"
            );
        }
        let mut b = FauxBureau::avec_appli();
        b.erreur_valeur = Some(erreur(UIA_DISPARU, "CurrentValue : 0x80040201"));
        assert_eq!(
            x(&mut b, "valeur --fenetre appli-essai --id champ"),
            introuvable("l'élément a disparu")
        );
        // Le marquage qui ne se lit pas fait échouer la lecture, sans aucune valeur lue : jamais un
        // « pas un mot de passe » par défaut.
        for s in ["valeur --id champ", "arbre"] {
            let mut b = FauxBureau::avec_appli();
            b.erreur_marquage = Some(erreur(0x8000_4005, "CurrentIsPassword : 0x80004005"));
            assert_eq!(
                x(&mut b, &format!("{s} --fenetre appli-essai")),
                echoue("CurrentIsPassword : 0x80004005"),
                "{s}"
            );
            assert!(valeurs_lues(&b).is_empty(), "{s}");
        }
    }

    #[test]
    fn rejoue_et_arrete_selon_l_attente() {
        // Arrêtent tout de suite : le mot de passe, le motif absent, l'élément disparu.
        for (s, issue) in [
            (
                "valeur --id motdepasse",
                refus("valeur non rendue : champ de mot de passe"),
            ),
            (
                "valeur --id depart",
                echoue("l'élément n'offre pas le motif Value"),
            ),
        ] {
            let mut b = FauxBureau::avec_appli();
            let i = x(
                &mut b,
                &format!("{s} --fenetre appli-essai --attendre 1000"),
            );
            assert_eq!(i, issue, "{s}");
            assert_eq!(ecoule(&b), 0, "{s}");
        }
        let mut b = FauxBureau::avec_appli();
        b.erreur_valeur = Some(erreur(UIA_DISPARU, "CurrentValue : 0x80040201"));
        let i = x(
            &mut b,
            "valeur --fenetre appli-essai --id champ --attendre 1000",
        );
        assert_eq!(i, introuvable("l'élément a disparu"));
        assert_eq!(ecoule(&b), 0);
        // Se rejouent jusqu'à la borne.
        for s in [
            "trouver --nom Toutes --rang 4",
            "trouver --nom Rien",
            "valeur --nom Rien",
            "valeur --nom Toutes --rang 4",
            "valeur --id champ --egale autre",
            "arbre --dans Rien",
            "focus --id depart",
        ] {
            let mut b = FauxBureau::avec_appli();
            let i = x(
                &mut b,
                &format!("{s} --fenetre appli-essai --attendre 1000"),
            );
            assert_eq!(i.code, Code::Introuvable, "{s}");
            assert_eq!(ecoule(&b), 1000, "{s}");
        }
        // Le focus hors de la fenêtre visée, l'échéance comptée depuis le premier essai.
        let mut b = FauxBureau::avec_appli();
        b.processus.push(p(300, 0, "autre.exe", Some(1)));
        b.premier_plan = Some(pp(9, 300, Vec::new()));
        let i = x(&mut b, "focus --fenetre appli-essai --attendre 1000");
        assert_eq!(i, refus("focus hors de la fenêtre visée"));
        assert_eq!(ecoule(&b), 1000);
    }

    #[test]
    fn valeur_sans_motif_sort_en_3() {
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(&mut b, "valeur --fenetre appli-essai --id depart"),
            echoue("l'élément n'offre pas le motif Value")
        );
        assert!(!appele(&b, |a| matches!(
            a,
            AppelFaux::RelireMarquage(_) | AppelFaux::LireValeur(_)
        )));
    }

    #[test]
    fn valeur_egale() {
        let ligne = Issue::fait(vec!["[Edit] <Champ> id=champ valeur=bonjour".into()]);
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(
                &mut b,
                "valeur --fenetre appli-essai --id champ --egale bonjour"
            ),
            ligne
        );
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(
                &mut b,
                "valeur --fenetre appli-essai --id champ --egale autre"
            ),
            introuvable("la valeur diffère de « autre »")
        );
        let mut b = FauxBureau::avec_appli();
        b.valeurs = BTreeMap::from([(
            4,
            VecDeque::from(["".to_string(), "".to_string(), "bonjour".to_string()]),
        )]);
        assert_eq!(
            x(
                &mut b,
                "valeur --fenetre appli-essai --id champ --egale bonjour --attendre 1000"
            ),
            ligne
        );
        assert_eq!(ecoule(&b), 200);
        // Les deux côtés se comparent après NFC.
        for (lue, egale) in [("e\u{301}", "é"), ("é", "e\u{301}")] {
            let mut b = FauxBureau::avec_appli();
            b.valeurs = BTreeMap::from([(4, VecDeque::from([lue.to_string()]))]);
            let s = format!("valeur --fenetre appli-essai --id champ --egale {egale}");
            assert_eq!(x(&mut b, &s).code, Code::Fait, "{lue}");
        }
        // Le texte cité s'écrit échappé.
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(
                &mut b,
                "valeur --fenetre appli-essai --id champ --egale a>b"
            ),
            introuvable(r"la valeur diffère de « a\>b »")
        );
    }

    #[test]
    fn selecteur_vide_sort_en_64() {
        for (s, message) in [
            (
                "valeur --fenetre appli-essai",
                "sélecteur vide : --nom, --contient, --type, --id, --classe ou --dans",
            ),
            (
                "trouver --fenetre appli-essai --type Bouton",
                "type inconnu : Bouton",
            ),
            (
                "focus --fenetre appli-essai --type Bouton",
                "type inconnu : Bouton",
            ),
        ] {
            let mut b = FauxBureau::avec_appli();
            assert_eq!(x(&mut b, s), usage(message), "{s}");
            assert!(
                !appele(&b, |a| matches!(
                    a,
                    AppelFaux::Fenetres | AppelFaux::Processus
                )),
                "{s}"
            );
        }
        // `trouver` et `focus` admettent le sélecteur vide.
        for s in ["trouver", "focus"] {
            let mut b = FauxBureau::avec_appli();
            assert_eq!(
                x(&mut b, &format!("{s} --fenetre appli-essai")).code,
                Code::Fait
            );
        }
    }

    #[test]
    fn defilables_liste_ce_qui_defile() {
        let mut b = FauxBureau::avec_appli();
        assert_eq!(
            x(&mut b, "defilables --fenetre appli-essai"),
            Issue::fait(vec!["[Group] <Cadre des lignes> id=cadre".into()])
        );
        // Un arbre sans `defile`, puis un élément qui offre Scroll sans défiler dans aucun sens.
        let mut sans = arbre_d_essai();
        sans[17].defile = None;
        let mut immobile = arbre_d_essai();
        immobile[17].defile = Some(Defile::default());
        for a in [sans, immobile] {
            let mut b = FauxBureau::avec_appli();
            b.arbres = VecDeque::from([a]);
            assert_eq!(
                x(&mut b, "defilables --fenetre appli-essai"),
                Issue::fait(Vec::new())
            );
        }
        // Un élément qui ne défile qu'horizontalement défile ; W, qui défilerait, n'est pas listée.
        let mut a = arbre_d_essai();
        a[17].defile = Some(Defile {
            vertical: false,
            horizontal: true,
        });
        a[0].defile = Some(Defile {
            vertical: true,
            horizontal: true,
        });
        let mut b = FauxBureau::avec_appli();
        b.arbres = VecDeque::from([a]);
        assert_eq!(
            x(&mut b, "defilables --fenetre appli-essai").sortie,
            vec!["[Group] <Cadre des lignes> id=cadre"]
        );
        // Un élément écarté qui défile n'est pas listé.
        let mut b = FauxBureau::avec_appli();
        possedee(&mut b);
        for a in &mut b.arbres {
            a[20].defile = Some(Defile {
                vertical: true,
                horizontal: false,
            });
        }
        assert_eq!(
            x(&mut b, "defilables --fenetre appli-essai").sortie,
            vec!["[Group] <Cadre des lignes> id=cadre"]
        );
        // La ligne porte `dans` : une liste (19) du groupe « Options » qui défile.
        let mut b = FauxBureau::avec_appli();
        for a in &mut b.arbres {
            a.push(ElementLu {
                defile: Some(Defile {
                    vertical: true,
                    horizontal: false,
                }),
                ..e(Some(13), 50_008, "Liste")
            });
        }
        assert_eq!(
            x(&mut b, "defilables --fenetre appli-essai").sortie,
            vec![
                "[Group] <Cadre des lignes> id=cadre",
                "[List] <Liste> dans=Options"
            ]
        );
    }

    #[test]
    fn lecture_ecrit_sa_ligne_au_journal() {
        for s in [
            "focus",
            "arbre",
            "trouver",
            "valeur --id champ",
            "defilables",
        ] {
            let mut b = FauxBureau::avec_appli();
            assert_eq!(
                x(&mut b, &format!("{s} --fenetre appli-essai")).code,
                Code::Fait
            );
            let nom = s.split(' ').next().unwrap_or_default();
            assert_eq!(
                b.journal,
                vec![format!("{TETE}{nom}\tappli-essai\t0\t\n")],
                "{s}"
            );
        }
    }

    // La couche doit rendre un arbre bien formé : sinon, échec du système, avant tout jugement.
    #[test]
    fn arbre_mal_forme_sort_en_3() {
        let mut b = FauxBureau::avec_appli();
        b.arbres = VecDeque::from([vec![e(None, FENETRE, "W"), e(Some(5), 50_000, "B")]]);
        assert_eq!(
            x(&mut b, "arbre --fenetre appli-essai"),
            echoue("arbre de l'automatisation mal formé")
        );
    }
}
