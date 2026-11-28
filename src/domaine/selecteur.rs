//! Le sélecteur d'un élément de l'automatisation (ADR-0006, « Le sélecteur ») : la normalisation
//! des textes comparés, l'analyse des options, les candidats, le choix d'un seul élément, et les
//! sous-arbres de `arbre --dans`.
//!
//! Les candidats sont tous les éléments de l'arbre sauf sa racine, la fenêtre retenue W, et les
//! éléments écartés (ADR-0005, « Ce qu'on lit reste dans la fenêtre retenue »), en ordre de
//! document ; les options se cumulent. `--nom`, `--contient` et `--dans` comparent après
//! `normaliser`, des deux côtés, sensibles à la casse ; `--id` et `--classe` en égalité exacte ;
//! `--type` prend un nom de la table des types, sans égard à la casse ASCII. L'arbre a la forme que
//! vérifie `element::verifier_la_forme`, et chaque fonction traite un élément `hors` comme absent.

use crate::domaine::cli::Selecteur;
use crate::domaine::element::ElementLu;
use crate::domaine::element::ancetres;
use crate::domaine::element::compte_pour_dans;
use crate::domaine::element::type_de_nom;
use crate::domaine::sortie::Arret;
use crate::domaine::sortie::echapper;
use unicode_normalization::UnicodeNormalization;

/// NFC, puis U+00A0, U+202F et U+2007 en U+0020.
pub fn normaliser(texte: &str) -> String {
    texte
        .nfc()
        .map(|c| match c {
            '\u{a0}' | '\u{202f}' | '\u{2007}' => ' ',
            c => c,
        })
        .collect()
}

/// 64 : « type inconnu : <type> » ; si `exige`, « sélecteur vide : … » sans --nom, --contient,
/// --type, --id, --classe ni --dans.
///
/// Le type tapé s'écrit échappé (ADR-0006, « Les messages »). `--rang` seul ne désigne rien : il
/// ne fait que départager les éléments que les autres options désignent.
pub fn analyser_le_selecteur(sel: &Selecteur, exige: bool) -> Result<(), Arret> {
    if let Some(genre) = &sel.genre
        && type_de_nom(genre).is_none()
    {
        return Err(Arret::Usage(format!("type inconnu : {}", echapper(genre))));
    }
    let options = [
        &sel.nom,
        &sel.contient,
        &sel.genre,
        &sel.id,
        &sel.classe,
        &sel.dans,
    ];
    if exige && options.iter().all(|o| o.is_none()) {
        return Err(Arret::Usage(
            "sélecteur vide : --nom, --contient, --type, --id, --classe ou --dans".to_string(),
        ));
    }
    Ok(())
}

/// Vrai si l'élément `i` répond à toutes les options de `sel`, `--rang` mis à part.
///
/// Un élément écarté ne répond jamais. `--dans` veut un ancêtre qui porte ce nom, à toute
/// profondeur, et qui compte (`compte_pour_dans`, comme pour le champ `dans=`) : ni la racine, ni
/// un ancêtre écarté, ni un ancêtre de type `Window` ou `Document` ne comptent, et deux groupes
/// emboîtés de même nom comptent tous deux. Un `--type` hors de la table ne répond jamais :
/// `analyser_le_selecteur` l'a refusé avant.
pub fn repond(arbre: &[ElementLu], i: usize, sel: &Selecteur) -> bool {
    let e = &arbre[i];
    let nom = normaliser(&e.nom);
    !e.hors
        && sel.nom.as_ref().is_none_or(|n| normaliser(n) == nom)
        && sel
            .contient
            .as_ref()
            .is_none_or(|c| nom.contains(&normaliser(c)))
        && sel
            .genre
            .as_ref()
            .is_none_or(|t| type_de_nom(t) == Some(e.genre))
        && sel.id.as_ref().is_none_or(|id| *id == e.id)
        && sel.classe.as_ref().is_none_or(|c| *c == e.classe)
        && sel.dans.as_ref().is_none_or(|d| {
            let d = normaliser(d);
            ancetres(arbre, i)
                .into_iter()
                .any(|a| groupe_nomme(arbre, a, &d))
        })
}

/// Les indices qui répondent, W exclu, en ordre de document.
pub fn candidats(arbre: &[ElementLu], sel: &Selecteur) -> Vec<usize> {
    (1..arbre.len())
        .filter(|&i| repond(arbre, i, sel))
        .collect()
}

/// Un seul élément : aucun (2), plusieurs sans --rang (2), le rang au-delà (2).
///
/// Sans candidat, « aucun élément ne répond au sélecteur », avec `--rang` ou sans : rien ne
/// répond, et le rang n'y est pour rien. Avec `--rang <r>`, le r-ième candidat, compté à partir de
/// 1, ou « aucun élément au rang <r> : <n> candidats » ; sans `--rang`, l'unique candidat, ou
/// « plusieurs éléments répondent au sélecteur : <n> ; --rang départage ».
pub fn choisir_un(arbre: &[ElementLu], sel: &Selecteur) -> Result<usize, Arret> {
    let candidats = candidats(arbre, sel);
    let n = candidats.len();
    match (sel.rang, candidats.as_slice()) {
        (_, []) => Err(Arret::Introuvable(
            "aucun élément ne répond au sélecteur".to_string(),
        )),
        (None, [seul]) => Ok(*seul),
        (None, _) => Err(Arret::Introuvable(format!(
            "plusieurs éléments répondent au sélecteur : {n} ; --rang départage"
        ))),
        (Some(r), _) => (r as usize)
            .checked_sub(1)
            .and_then(|k| candidats.get(k))
            .copied()
            .ok_or_else(|| {
                Arret::Introuvable(format!("aucun élément au rang {r} : {n} candidats"))
            }),
    }
}

/// Les racines des sous-arbres de `arbre --dans <nom>` : les plus extérieures, hors W, Window et
/// Document.
///
/// Une racine porte ce nom, comparé après `normaliser`, n'est pas écartée, et n'a aucun ancêtre qui
/// serait lui-même une racine : un groupe de même nom emboîté dans un autre se montre dans le
/// sous-arbre de celui-ci. En ordre de document.
pub fn sous_arbres(arbre: &[ElementLu], nom: &str) -> Vec<usize> {
    let nom = normaliser(nom);
    (0..arbre.len())
        .filter(|&k| {
            groupe_nomme(arbre, k, &nom)
                && !ancetres(arbre, k)
                    .into_iter()
                    .any(|a| groupe_nomme(arbre, a, &nom))
        })
        .collect()
}

/// Vrai si l'élément `k` compte pour `--dans` et porte `nom`, déjà normalisé. Ce qui compte, c'est
/// `compte_pour_dans`, la règle du champ `dans=` : un élément dont la ligne dit `dans=X` répond
/// ainsi à `--dans X`.
fn groupe_nomme(arbre: &[ElementLu], k: usize, nom: &str) -> bool {
    let e = &arbre[k];
    compte_pour_dans(e) && normaliser(&e.nom) == nom
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domaine::cli::Commande;
    use crate::domaine::cli::analyser;
    use crate::domaine::cli::essai::a;
    use crate::domaine::element::BARRE_DE_TITRE;
    use crate::domaine::element::DOCUMENT;
    use crate::domaine::element::FENETRE;
    use crate::domaine::element::GROUPE;
    use crate::domaine::element::VOLET;
    use crate::domaine::element::dans_de;
    use crate::domaine::element::essai::arbre_d_essai;
    use crate::domaine::element::essai::e;

    /// Le sélecteur que donnent ces options de `trouver`, découpées sur les espaces.
    fn sel(options: &str) -> Selecteur {
        match analyser(&a(&format!("pilote trouver --fenetre x {options}"))) {
            Ok(Commande::Trouver { selecteur, .. }) => selecteur,
            autre => panic!("{options} : {autre:?}"),
        }
    }

    #[test]
    fn nom_compte_les_insecables_pour_des_espaces() {
        let mut a = arbre_d_essai();
        for n in [
            "Nom\u{a0}complet",
            "Nom\u{202f}complet",
            "Nom\u{2007}complet",
        ] {
            a[4].nom = n.into();
            assert_eq!(
                candidats(
                    &a,
                    &Selecteur {
                        nom: Some("Nom complet".into()),
                        ..Default::default()
                    }
                ),
                vec![4],
                "{n:?}"
            );
        }
        a[4].nom = "Cafe\u{301}".into();
        assert_eq!(
            candidats(
                &a,
                &Selecteur {
                    nom: Some("Café".into()),
                    ..Default::default()
                }
            ),
            vec![4]
        );
    }
    #[test]
    fn nom_est_sensible_a_la_casse_et_contient_une_sous_chaine() {
        let a = arbre_d_essai();
        assert!(candidats(&a, &sel("--nom départ")).is_empty());
        assert_eq!(candidats(&a, &sel("--contient part")), vec![3]);
    }
    #[test]
    fn type_sans_egard_a_la_casse() {
        assert_eq!(
            candidats(&arbre_d_essai(), &sel("--type radiobutton")),
            vec![8, 10, 12]
        );
    }
    #[test]
    fn id_et_classe_exacts() {
        let mut a = arbre_d_essai();
        assert_eq!(candidats(&a, &sel("--id champ")), vec![4]);
        assert!(candidats(&a, &sel("--id Champ")).is_empty());
        a[3].classe = "btn".into();
        assert_eq!(candidats(&a, &sel("--classe btn")), vec![3]);
        assert!(candidats(&a, &sel("--classe bt")).is_empty());
        // L'égalité est exacte, sans la normalisation de --nom : une insécable n'y vaut pas une
        // espace.
        a[4].id = "un\u{a0}champ".into();
        assert!(
            candidats(
                &a,
                &Selecteur {
                    id: Some("un champ".into()),
                    ..Default::default()
                }
            )
            .is_empty()
        );
        a[3].classe = "b\u{a0}tn".into();
        assert!(
            candidats(
                &a,
                &Selecteur {
                    classe: Some("b tn".into()),
                    ..Default::default()
                }
            )
            .is_empty()
        );
    }
    #[test]
    fn dans_garde_tout_ancetre_hors_fenetre_et_document() {
        let mut a = arbre_d_essai();
        assert_eq!(candidats(&a, &sel("--dans Options")), vec![14, 15, 16]);
        let appli = Selecteur {
            dans: Some("Appli d'essai".into()),
            ..Default::default()
        };
        // W et le Document portent ce nom : aucun ne compte.
        assert!(candidats(&a, &appli).is_empty());
        a[0].nom = "Essai".into();
        a[2].nom = "Essai".into();
        assert!(candidats(&a, &sel("--dans Essai")).is_empty());
        // Le témoin : le Pane compte.
        a[1].nom = "Essai".into();
        assert_eq!(
            candidats(&a, &sel("--dans Essai")),
            (2..=18).collect::<Vec<_>>()
        );
        // Un dialogue dans W, avec un bouton ; un ancêtre Window ne compte pas.
        let dialogue = a.len();
        a.push(e(Some(2), FENETRE, "Dialogue"));
        a.push(e(Some(dialogue), 50_000, "Fermer"));
        assert!(candidats(&a, &sel("--dans Dialogue")).is_empty());
    }
    #[test]
    fn candidats_excluent_la_racine_et_les_ecartes() {
        let mut a = arbre_d_essai();
        assert_eq!(candidats(&a, &sel("--contient Appli")), vec![2]);
        a[4].hors = true;
        assert!(candidats(&a, &sel("--id champ")).is_empty());
    }
    #[test]
    fn choisir_un_refuse_l_ambiguite_et_le_rang_au_dela() {
        let a = arbre_d_essai();
        assert_eq!(choisir_un(&a, &sel("--id champ")), Ok(4)); // un candidat unique, sans --rang
        assert_eq!(
            choisir_un(&a, &sel("--nom Toutes")),
            Err(Arret::Introuvable(
                "plusieurs éléments répondent au sélecteur : 3 ; --rang départage".into()
            ))
        );
        assert_eq!(choisir_un(&a, &sel("--nom Toutes --rang 3")), Ok(12));
        assert_eq!(
            choisir_un(&a, &sel("--nom Toutes --rang 4")),
            Err(Arret::Introuvable(
                "aucun élément au rang 4 : 3 candidats".into()
            ))
        );
        assert_eq!(
            choisir_un(&a, &sel("--nom Rien")),
            Err(Arret::Introuvable(
                "aucun élément ne répond au sélecteur".into()
            ))
        );
    }
    #[test]
    fn sous_arbres_les_plus_exterieurs() {
        let mut a = arbre_d_essai();
        assert_eq!(sous_arbres(&a, "Options"), vec![13]);
        let dialogue = a.len();
        a.push(e(Some(2), FENETRE, "Dialogue"));
        a.push(e(Some(dialogue), 50_000, "Fermer"));
        assert!(sous_arbres(&a, "Dialogue").is_empty());
    }
    #[test]
    fn selecteur_vide_et_type_inconnu() {
        assert_eq!(
            analyser_le_selecteur(&Selecteur::default(), true),
            Err(Arret::Usage(
                "sélecteur vide : --nom, --contient, --type, --id, --classe ou --dans".into()
            ))
        );
        assert_eq!(analyser_le_selecteur(&Selecteur::default(), false), Ok(()));
        assert_eq!(analyser_le_selecteur(&sel("--id x"), true), Ok(()));
        assert_eq!(
            analyser_le_selecteur(
                &Selecteur {
                    rang: Some(2),
                    ..Default::default()
                },
                true
            ),
            Err(Arret::Usage(
                "sélecteur vide : --nom, --contient, --type, --id, --classe ou --dans".into()
            ))
        );
        assert_eq!(
            analyser_le_selecteur(&sel("--type Bouton"), false),
            Err(Arret::Usage("type inconnu : Bouton".into()))
        );
    }

    // `--contient` et `--dans`, comme `--nom`, comparent après la normalisation, des deux côtés :
    // celui de l'élément et celui de l'option ; `arbre --dans` de même.
    #[test]
    fn contient_et_dans_comparent_apres_normalisation() {
        assert_eq!(
            normaliser("Cafe\u{301}\u{a0}au\u{202f}lait\u{2007}!"),
            "Café au lait !"
        );
        let dans = |d: &str| Selecteur {
            dans: Some(d.into()),
            ..Default::default()
        };
        let contient = |c: &str| Selecteur {
            contient: Some(c.into()),
            ..Default::default()
        };
        // Le côté de l'élément : son nom porte l'insécable ou la lettre décomposée.
        let mut a = arbre_d_essai();
        a[13].nom = "Mes\u{a0}options".into();
        a[3].nom = "De\u{301}part".into();
        assert_eq!(candidats(&a, &dans("Mes options")), vec![14, 15, 16]);
        assert_eq!(sous_arbres(&a, "Mes options"), vec![13]);
        assert_eq!(candidats(&a, &contient("épa")), vec![3]);
        // Le côté de l'option : une insécable et une lettre décomposée y valent leur forme normale.
        a[13].nom = "Mes options".into();
        a[3].nom = "Départ immédiat".into();
        assert_eq!(candidats(&a, &dans("Mes\u{202f}options")), vec![14, 15, 16]);
        assert_eq!(sous_arbres(&a, "Mes\u{2007}options"), vec![13]);
        assert_eq!(candidats(&a, &contient("e\u{301}part\u{a0}imm")), vec![3]);
        let nom = Selecteur {
            nom: Some("De\u{301}part\u{a0}immédiat".into()),
            ..Default::default()
        };
        assert_eq!(candidats(&a, &nom), vec![3]);
    }

    // Le type tapé s'écrit échappé dans le message, qui tient en une ligne (ADR-0006, « Les
    // messages »).
    #[test]
    fn type_inconnu_echappe() {
        let sel = Selecteur {
            genre: Some("a\nb".into()),
            ..Default::default()
        };
        assert_eq!(
            analyser_le_selecteur(&sel, true),
            Err(Arret::Usage(r"type inconnu : a\nb".into()))
        );
    }

    // Un groupe écarté, avec son sous-arbre, n'est la racine d'aucun sous-arbre de `arbre --dans`.
    #[test]
    fn sous_arbres_ignorent_les_ecartes() {
        let mut a = arbre_d_essai();
        for x in &mut a[13..=16] {
            x.hors = true;
        }
        assert!(sous_arbres(&a, "Options").is_empty());
    }

    // Une session lit `dans=X` sur une ligne de `trouver`, puis désigne l'élément par `--dans X` :
    // le champ (`dans_de`) et l'option comptent les mêmes ancêtres, si bien que chaque candidat dont
    // la ligne porte `dans=X` répond à `--dans X`. L'arbre d'essai gagne, chacun avec un enfant, ce
    // qui ne compte pas ou compte à la limite : un dialogue `Window`, une barre de titre nommée, un
    // `Document` imbriqué nommé, un groupe écarté, et un groupe dont le nom porte une insécable.
    #[test]
    fn dans_lu_sur_une_ligne_designe_l_element() {
        let mut a = arbre_d_essai();
        assert_eq!(
            a.len(),
            19,
            "arbre_d_essai a changé : renuméroter les éléments ajoutés ici"
        );
        a.push(e(Some(2), FENETRE, "Dialogue")); // 19
        a.push(e(Some(19), 50_000, "Fermer")); // 20
        a.push(e(Some(0), BARRE_DE_TITRE, "Barre")); // 21
        a.push(e(Some(21), 50_000, "Réduire")); // 22
        a.push(e(Some(2), DOCUMENT, "Cadre intégré")); // 23
        a.push(e(Some(23), 50_005, "Lien")); // 24
        // Un groupe écarté sous « Couleur », son enfant laissé lisible : le cas isole la règle de
        // l'écart, que `borner` étend sinon au sous-arbre entier.
        a.push(ElementLu {
            hors: true,
            ..e(Some(7), GROUPE, "Écarté")
        }); // 25
        a.push(e(Some(25), 50_000, "Pastel")); // 26
        a.push(e(Some(2), GROUPE, "Mise\u{a0}en page")); // 27
        a.push(e(Some(27), 50_000, "Marges")); // 28
        let lignes: Vec<(usize, &str)> = candidats(&a, &Selecteur::default())
            .into_iter()
            .filter_map(|i| dans_de(&a, i).map(|n| (i, n)))
            .collect();
        for &(i, n) in &lignes {
            let sel = Selecteur {
                dans: Some(n.into()),
                ..Default::default()
            };
            assert!(candidats(&a, &sel).contains(&i), "{i} : dans={n:?}");
        }
        // Les candidats dont la ligne porte `dans=`, pour que la boucle ne soit pas vide.
        assert_eq!(
            lignes,
            [
                (8, "Couleur"),
                (10, "Taille"),
                (12, "Forme"),
                (14, "Options"),
                (15, "Options"),
                (16, "Options"),
                (22, "Barre"),
                (26, "Couleur"),
                (28, "Mise\u{a0}en page"),
            ]
        );
    }

    // `--nom` et `--id` comparent en égalité : ni une partie stricte du nom ou de l'identifiant, ni
    // un texte qui le contient, ne désignent l'élément. C'est ce qui sépare `--nom` de `--contient`.
    #[test]
    fn nom_et_id_en_egalite_et_non_en_sous_chaine() {
        let mut a = arbre_d_essai();
        a[4].nom = "Nom complet".into();
        assert_eq!(candidats(&a, &sel("--contient Nom")), vec![4]); // le témoin
        assert!(candidats(&a, &sel("--nom Nom")).is_empty());
        assert!(candidats(&a, &sel("--nom complet")).is_empty());
        let plus_long = Selecteur {
            nom: Some("Nom complet bis".into()),
            ..Default::default()
        };
        assert!(candidats(&a, &plus_long).is_empty());
        assert!(candidats(&a, &sel("--id cham")).is_empty());
        assert!(candidats(&a, &sel("--id hamp")).is_empty());
        assert!(candidats(&a, &sel("--id champs")).is_empty());
    }

    // Chacune des six options, seule, rend le sélecteur non vide ; `--rang` seul ne le fait pas
    // (`selecteur_vide_et_type_inconnu`).
    #[test]
    fn chaque_option_seule_rend_le_selecteur_non_vide() {
        for options in [
            "--nom n",
            "--contient c",
            "--type Button",
            "--id i",
            "--classe k",
            "--dans d",
        ] {
            assert_eq!(
                analyser_le_selecteur(&sel(options), true),
                Ok(()),
                "{options}"
            );
        }
    }

    // Sans candidat, le rang n'y est pour rien : rien ne répond, et le message le dit, non « aucun
    // élément au rang <r> : 0 candidats ».
    #[test]
    fn rang_sans_candidat_dit_qu_aucun_element_ne_repond() {
        assert_eq!(
            choisir_un(&arbre_d_essai(), &sel("--nom Rien --rang 2")),
            Err(Arret::Introuvable(
                "aucun élément ne répond au sélecteur".into()
            ))
        );
    }

    // Deux groupes frères de même nom sont deux racines de `arbre --dans`, en ordre de document ; un
    // groupe de ce nom emboîté dans le second se montre dans le sous-arbre de celui-ci.
    #[test]
    fn sous_arbres_freres_en_ordre_de_document() {
        let mut a = arbre_d_essai();
        let premier = a.len();
        a.push(e(Some(2), GROUPE, "Réglages"));
        a.push(e(Some(premier), 50_000, "Appliquer"));
        let second = a.len();
        a.push(e(Some(2), GROUPE, "Réglages"));
        let emboite = a.len();
        a.push(e(Some(second), GROUPE, "Réglages"));
        a.push(e(Some(emboite), 50_000, "Annuler"));
        assert_eq!(sous_arbres(&a, "Réglages"), vec![premier, second]);
    }

    // La racine ne compte jamais pour `--dans`, `arbre --dans` ni le champ `dans=`, par sa place et
    // non par son type : l'automatisation peut typer `Pane` une fenêtre de premier niveau, et son
    // titre désignerait sinon tout l'arbre.
    #[test]
    fn racine_volet_ne_compte_pas_pour_dans() {
        let mut a = arbre_d_essai();
        a[0].genre = VOLET;
        a[0].nom = "Racine".into();
        assert!(candidats(&a, &sel("--dans Racine")).is_empty());
        assert!(sous_arbres(&a, "Racine").is_empty());
        for i in candidats(&a, &Selecteur::default()) {
            assert_ne!(dans_de(&a, i), Some("Racine"), "{i}");
        }
    }
}
