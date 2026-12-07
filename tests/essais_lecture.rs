//! Les essais de bout en bout de la lecture et de la capture, contre l'application d'essai, sur le
//! runner Windows de la CI : l'arbre d'une page de WebView2 et sa sonde, le focus, le sélecteur et
//! ses groupes, la valeur et le mot de passe, la fenêtre possédée d'un autre processus, l'attente,
//! la capture relue et rognée, l'hôte figé et la page figée. Ce sont les premiers essais qui
//! exercent l'automatisation et la capture de la couche Windows. Ils pilotent le bureau, et ne
//! tournent jamais sur le poste (`CLAUDE.md` : la CI seule les lance).
//!
//! Chromium sert l'arbre depuis la copie du navigateur, qui suit la page en différé : une lecture
//! qui suit un geste attend d'abord l'événement de la page qui prouve le geste, puis `CALME`, ou
//! bien une lecture qui attend (`--attendre`) précède la lecture unique qu'on juge. Une preuve
//! négative a son témoin : une précondition vérifiée, qui la rend probante.
//!
//! La première lecture d'une application la trouve aussi incomplète : sur le runner, Chromium ne
//! sert souvent d'abord qu'un arbre réduit, sans le choix d'un bouton radio ni un paragraphe vide, et la
//! lecture suivante le rend complet (LE-3 du registre). Un essai qui compare deux arbres lit donc
//! le premier une fois posé (`arbre_pose`), et `lecture_sonde_un_document_vide` écrit ce qui
//! sépare la première lecture de l'arbre posé.

#![cfg(windows)]

mod commun;

use commun::Appli;
use commun::CALME;
use commun::DELAI;
use commun::Profil;
use commun::Sortie;
use commun::cadre_dwm;
use commun::enfants_uia;
use commun::est_reduite;
use commun::exiger_96_dpi;
use commun::fenetre_au_point;
use commun::fenetre_de;
use commun::image_png;
use commun::lancer_appli;
use commun::pilote;
use commun::proprietaire_de;
use commun::rectangle;
use commun::sonder;
use commun::zone_cliente;
use std::fs;
use std::path::Path;
use std::thread;
use std::time::Duration;
use std::time::Instant;

/// Le processus de l'application d'essai, que chaque lecture vise.
const APPLI: &str = "appli-essai";

/// Le refus d'une valeur marquée mot de passe.
const MOT_DE_PASSE: &str = "valeur non rendue : champ de mot de passe";

/// L'échec d'une lecture ou d'une capture dont la fenêtre ne répond pas.
const NE_REPOND_PAS: &str = "échec du système : la fenêtre ne répond pas";

/// Le plus long qu'une lecture met à refuser un hôte figé, ou à rendre l'arbre d'une page figée :
/// la réponse de la fenêtre s'attend 2 s, et la lecture ne doit jamais attendre la fin du gel.
const GEL_MAX: Duration = Duration::from_secs(6);

/// Le temps que `lecture_sonde_un_document_vide` laisse à une seconde application, après son
/// `pret`, avant de la lire pour la première fois.
const TARD: Duration = Duration::from_secs(2);

/// La durée du gel de l'hôte et de celui de la page, que l'application d'essai fixe.
const GEL: Duration = Duration::from_secs(8);

/// `pilote <commande> --fenetre appli-essai <options>`, dans `profil`.
fn viser(profil: &Profil, commande: &str, options: &[&str]) -> Sortie {
    let mut args = vec![commande, "--fenetre", APPLI];
    args.extend_from_slice(options);
    pilote(profil, &args, None)
}

/// Les options `debut`, puis `suite`, en une seule liste.
fn avec<'a>(debut: &[&'a str], suite: &[&'a str]) -> Vec<&'a str> {
    [debut, suite].concat()
}

/// Le code et le message d'une sortie, pour les comparer d'un trait.
fn issue(s: &Sortie) -> (i32, String) {
    (s.code, s.message())
}

/// La seule ligne de la sortie standard d'une commande sortie en 0 ; panique sinon.
fn seule_ligne(s: &Sortie) -> String {
    assert_eq!(s.code, 0, "{}", s.message());
    let lignes = s.lignes();
    assert_eq!(lignes.len(), 1, "{lignes:?}");
    lignes.into_iter().next().expect("une ligne")
}

/// La première ligne de `lignes` qui, blancs de tête ôtés, commence par `debut`.
fn ligne_qui_commence<'a>(lignes: &'a [String], debut: &str) -> Option<&'a String> {
    lignes.iter().find(|l| l.trim_start().starts_with(debut))
}

/// La valeur du champ `cle` d'une ligne, celle de sa dernière occurrence ` <cle>=`, lue jusqu'à
/// l'espace suivante ; panique s'il manque. Elle ne vaut que pour un champ sans guillemets.
fn champ<'a>(ligne: &'a str, cle: &str) -> &'a str {
    let marque = format!(" {cle}=");
    let debut = ligne
        .rfind(&marque)
        .unwrap_or_else(|| panic!("pas de champ {cle} : {ligne}"))
        + marque.len();
    ligne[debut..].split(' ').next().unwrap_or_default()
}

/// Le champ `cle` d'une ligne, lu comme un nombre ; panique s'il manque ou n'en est pas un.
fn nombre(ligne: &str, cle: &str) -> u32 {
    champ(ligne, cle)
        .parse()
        .unwrap_or_else(|_| panic!("{cle} n'est pas un nombre : {ligne}"))
}

/// Le champ `zone-cliente=<x>,<y>,<l>,<h>` d'une ligne `[Capture]` ; panique s'il manque.
fn zone_de_la_ligne(ligne: &str) -> (i32, i32, u32, u32) {
    let lus: Vec<&str> = champ(ligne, "zone-cliente").split(',').collect();
    let entier = |i: usize| -> i64 {
        lus.get(i)
            .and_then(|t| t.parse().ok())
            .unwrap_or_else(|| panic!("zone-cliente mal formée : {ligne}"))
    };
    assert_eq!(lus.len(), 4, "zone-cliente mal formée : {ligne}");
    let etroit = |v: i64| i32::try_from(v).expect("une coordonnée");
    let positif = |v: i64| u32::try_from(v).expect("une taille");
    (
        etroit(entier(0)),
        etroit(entier(1)),
        positif(entier(2)),
        positif(entier(3)),
    )
}

/// Capture l'application dans `<profil>/<nom>`, à la racine du profil, où l'étape de dépôt de la CI
/// prend les PNG, et rend ce que `pilote` a rendu.
fn capturer(profil: &Profil, nom: &str) -> Sortie {
    let chemin = profil.racine.join(nom);
    viser(
        profil,
        "capture",
        &["--sortie", chemin.to_str().expect("un chemin en Unicode")],
    )
}

/// Vrai si la sortie de `fenetres` donne `premier-plan=oui` à la ligne du processus `processus`.
fn premier_plan_a(fenetres: &Sortie, processus: &str) -> bool {
    let marque = format!(" processus={processus} ");
    fenetres
        .lignes()
        .iter()
        .any(|l| l.contains(&marque) && l.ends_with(" premier-plan=oui"))
}

/// Les lignes d'`arbre`, sorti en 0 ; panique sinon.
fn lire_l_arbre(profil: &Profil) -> Vec<String> {
    let a = viser(profil, "arbre", &[]);
    assert_eq!(a.code, 0, "{}", a.message());
    a.lignes()
}

/// L'arbre de l'application une fois posé, pour le comparer à un arbre lu plus tard. Chromium ne
/// sert souvent à la première lecture qu'un arbre réduit, qu'il complète ensuite : une lecture qui attend
/// le paragraphe vide `annonce`, que seul l'arbre complet porte, précède donc l'arbre rendu. Le
/// témoin : deux lectures séparées d'un calme rendent le même arbre, sinon la comparaison qui suit
/// ne prouverait rien.
fn arbre_pose(profil: &Profil) -> Vec<String> {
    let complet = viser(
        profil,
        "trouver",
        &["--id", "annonce", "--attendre", "5000"],
    );
    assert_eq!(complet.code, 0, "{}", complet.message());
    thread::sleep(CALME);
    let premier = lire_l_arbre(profil);
    thread::sleep(CALME);
    let second = lire_l_arbre(profil);
    assert!(
        premier == second,
        "l'arbre ne tient pas en place : l'essai ne prouverait rien ; {premier:?} puis {second:?}"
    );
    second
}

/// Ce qu'une lecture de l'arbre change à la précédente : les lignes parues, puis les lignes
/// disparues, blancs de tête ôtés.
fn ecart(avant: &[String], apres: &[String]) -> (Vec<String>, Vec<String>) {
    let absentes = |de: &[String], dans: &[String]| -> Vec<String> {
        de.iter()
            .filter(|l| !dans.contains(l))
            .map(|l| l.trim_start().to_string())
            .collect()
    };
    (absentes(apres, avant), absentes(avant, apres))
}

/// Attend le `clic` de l'élément `id`, qui prouve qu'un `invoquer` a agi dans la page ; panique s'il
/// ne paraît pas en 5 s.
fn attendre_le_clic(appli: &Appli, id: &str) {
    let recu = sonder(DELAI, || {
        appli
            .lire_evenements()
            .iter()
            .any(|e| e.genre == "clic" && e.id == id)
    });
    assert!(recu, "aucun clic de {id} : {:?}", appli.lignes());
}

/// Sitôt `pret`, la première lecture de l'automatisation rend la fenêtre en tête, puis la page,
/// sans rien sur la sortie d'erreur. Sur le runner, le document n'est déjà plus vide à cette
/// lecture, qui ne dure pas un pas de sonde de plus qu'une autre : l'essai exerce la couche, pas la
/// sonde du document vide, que le domaine tient seul. L'arbre lu s'écrit sur la sortie d'erreur de
/// l'essai, et les essais suivants se lisent contre lui. Il est réduit : l'essai lit ensuite
/// l'arbre posé, et écrit ce qui les sépare. Puis il lit une seconde application pour la première
/// fois 2 s après son `pret`, et écrit, sans en juger, si son arbre est encore réduit : c'est ce
/// qui dit si l'arbre se complète avec le temps, ou parce qu'un client l'a lu.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn lecture_sonde_un_document_vide() {
    let _appli = lancer_appli(APPLI, &[]);
    let profil = Profil::neuf("sonde");
    let a = viser(&profil, "arbre", &[]);
    let lignes = a.lignes();
    eprintln!(
        "arbre en {} ms, {} lignes :\n{}",
        a.duree.as_millis(),
        lignes.len(),
        lignes.join("\n")
    );
    assert_eq!(a.code, 0, "{}", a.message());
    assert!(
        lignes
            .first()
            .is_some_and(|l| l.starts_with("[Window] <Appli d'essai>")),
        "{lignes:?}"
    );
    assert!(
        ligne_qui_commence(&lignes, "[Button] <Départ> id=depart").is_some(),
        "{lignes:?}"
    );
    assert_eq!(a.message(), "");
    let pose = arbre_pose(&profil);
    let (parues, disparues) = ecart(&lignes, &pose);
    eprintln!(
        "l'arbre posé, {} lignes ; parues depuis la première lecture : {parues:?} ; disparues : \
         {disparues:?}",
        pose.len()
    );
    let _tardive = lancer_appli("autre", &[]);
    thread::sleep(TARD);
    let t = pilote(&profil, &["arbre", "--fenetre", "autre"], None);
    let tardives = t.lignes();
    eprintln!(
        "première lecture {} ms après `pret` : code {}, {} lignes, le paragraphe vide {}",
        TARD.as_millis(),
        t.code,
        tardives.len(),
        if ligne_qui_commence(&tardives, "[Group] id=annonce").is_some() {
            "présent"
        } else {
            "absent"
        }
    );
}

/// Trois champs d'une ligne passent, dans la couche, d'une propriété en cache à une clé : le
/// raccourci de la recherche, l'état de la case, et l'annonce du paragraphe vivant. Ce paragraphe
/// porte `annonce=polite` dès le chargement : l'essai ne prouve pas ce qu'« Annoncer » y écrit.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn lecture_rend_raccourci_annonce_et_etat() {
    let appli = lancer_appli(APPLI, &[]);
    let profil = Profil::neuf("champs");
    let r = seule_ligne(&viser(&profil, "trouver", &["--id", "recherche"]));
    assert!(r.contains(" raccourci=/"), "{r}");
    let c = seule_ligne(&viser(&profil, "trouver", &["--id", "case"]));
    assert!(c.contains(" etat=decoche"), "{c}");
    let i = viser(&profil, "invoquer", &["--id", "annoncer"]);
    assert_eq!(issue(&i), (0, String::new()));
    attendre_le_clic(&appli, "annoncer");
    let a = seule_ligne(&viser(
        &profil,
        "trouver",
        &["--id", "annonce", "--attendre", "3000"],
    ));
    assert!(a.contains(" annonce=polite"), "{a}");
}

/// `focus` rend l'élément focalisé de la fenêtre au premier plan : le champ, vide, que
/// l'application focalise à son chargement.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn focus_rend_l_element_focalise() {
    let _appli = lancer_appli(APPLI, &["--focus", "champ"]);
    let profil = Profil::neuf("focus");
    let a = pilote(&profil, &["activer", "--fenetre", APPLI], None);
    assert_eq!(a.code, 0, "{}", a.message());
    let f = seule_ligne(&viser(
        &profil,
        "focus",
        &["--id", "champ", "--attendre", "3000"],
    ));
    assert!(f.starts_with("[Edit] <Champ> id=champ"), "{f}");
    assert!(f.contains(" valeur=\"\""), "{f}");
}

/// Le focus du système est dans une autre fenêtre : `focus` refuse, sans nom ni valeur. Le témoin :
/// la copie tient bien le premier plan quand `focus` est demandé.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn focus_hors_de_la_fenetre_visee_sort_en_1() {
    let _appli = lancer_appli(APPLI, &["--focus", "champ"]);
    let _autre = lancer_appli("autre", &[]);
    let profil = Profil::neuf("focus-hors");
    let a = pilote(&profil, &["activer", "--fenetre", "autre"], None);
    assert_eq!(a.code, 0, "{}", a.message());
    let avant = pilote(&profil, &["fenetres"], None);
    assert!(
        premier_plan_a(&avant, "autre"),
        "autre ne tient pas le premier plan : l'essai ne prouverait rien ; {:?}",
        avant.lignes()
    );
    let f = viser(&profil, "focus", &[]);
    assert_eq!(issue(&f), (1, "focus hors de la fenêtre visée".to_string()));
    assert!(f.sortie.is_empty(), "{:?}", f.lignes());
}

/// Trois boutons radio du même nom, que seul leur groupe départage : `trouver` les rend tous avec
/// leur groupe et leur rang, `--dans` n'en garde qu'un, et un geste sans départage sort en 2.
/// Chaque sélecteur porte `--type RadioButton`, pour qu'un texte « Toutes » de Chromium ne compte
/// pas.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn trois_toutes_departages_par_dans() {
    let _appli = lancer_appli(APPLI, &[]);
    let profil = Profil::neuf("toutes");
    let radio = ["--type", "RadioButton", "--nom", "Toutes"];
    let t = viser(&profil, "trouver", &radio);
    assert_eq!(t.code, 0, "{}", t.message());
    let lignes = t.lignes();
    assert_eq!(lignes.len(), 3, "{lignes:?}");
    for (ligne, fin) in lignes.iter().zip([
        " dans=Couleur rang=1",
        " dans=Taille rang=2",
        " dans=Forme rang=3",
    ]) {
        assert!(ligne.starts_with("[RadioButton] <Toutes>"), "{lignes:?}");
        assert!(ligne.ends_with(fin), "{lignes:?}");
    }
    let une = seule_ligne(&viser(
        &profil,
        "trouver",
        &avec(&radio, &["--dans", "Taille"]),
    ));
    assert!(une.contains(" id=taille-toutes"), "{une}");
    let f = viser(&profil, "focaliser", &radio);
    assert_eq!(
        issue(&f),
        (
            2,
            "plusieurs éléments répondent au sélecteur : 3 ; --rang départage".to_string()
        )
    );
}

/// Deux groupes emboîtés du même nom : `--dans Options` garde les cases des deux, et `arbre --dans
/// Options` ne montre qu'un sous-arbre, celui du plus extérieur, le second indenté sous lui.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn groupes_emboites_de_meme_nom() {
    let _appli = lancer_appli(APPLI, &[]);
    let profil = Profil::neuf("groupes");
    let t = viser(
        &profil,
        "trouver",
        &["--type", "CheckBox", "--dans", "Options"],
    );
    assert_eq!(t.code, 0, "{}", t.message());
    let lignes = t.lignes();
    assert_eq!(lignes.len(), 2, "{lignes:?}");
    for (ligne, id) in lignes.iter().zip(["option-externe", "option-interne"]) {
        assert!(ligne.contains(&format!(" id={id} ")), "{lignes:?}");
        assert!(ligne.contains(" dans=Options "), "{lignes:?}");
    }
    let a = viser(&profil, "arbre", &["--dans", "Options"]);
    assert_eq!(a.code, 0, "{}", a.message());
    let lignes = a.lignes();
    assert!(
        lignes
            .first()
            .is_some_and(|l| l.starts_with("[Group] <Options>")),
        "{lignes:?}"
    );
    assert_eq!(
        lignes
            .iter()
            .filter(|l| l.starts_with("[Group] <Options>"))
            .count(),
        1,
        "{lignes:?}"
    );
    assert!(
        lignes.iter().any(|l| l.starts_with("  [Group] <Options>")),
        "{lignes:?}"
    );
    let interne = ligne_qui_commence(&lignes, "[CheckBox] <Option interne>")
        .unwrap_or_else(|| panic!("pas d'option interne : {lignes:?}"));
    let retrait = interne.len() - interne.trim_start().len();
    assert!(retrait > 2, "{lignes:?}");
}

/// La valeur d'un champ de mot de passe ne sort par aucune lecture : ni `arbre`, ni `valeur`, même
/// avec `--egale` pour oracle, ni `trouver`, ni `focus`. Le témoin : le champ porte bien « abc »
/// quand on lit, d'après sa troisième saisie.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn mot_de_passe_ne_sort_jamais() {
    let appli = lancer_appli(APPLI, &["--focus", "motdepasse"]);
    let profil = Profil::neuf("motdepasse");
    let t = viser(&profil, "taper", &["--texte", "abc"]);
    assert_eq!(t.code, 0, "{}", t.message());
    let saisies = || {
        appli
            .lire_evenements()
            .iter()
            .filter(|e| e.genre == "saisie" && e.id == "motdepasse")
            .count()
    };
    assert!(sonder(DELAI, || saisies() >= 3), "{:?}", appli.lignes());
    thread::sleep(CALME);
    assert_eq!(appli.derniere_saisie("motdepasse").as_deref(), Some("abc"));

    let a = viser(&profil, "arbre", &[]);
    assert_eq!(a.code, 0, "{}", a.message());
    let lignes = a.lignes();
    let du_champ = lignes
        .iter()
        .find(|l| l.contains(" id=motdepasse"))
        .unwrap_or_else(|| panic!("pas de champ de mot de passe : {lignes:?}"));
    assert!(du_champ.contains(" motdepasse=oui"), "{du_champ}");
    assert!(!du_champ.contains("valeur="), "{du_champ}");
    assert!(!lignes.iter().any(|l| l.contains("abc")), "{lignes:?}");

    let v = viser(&profil, "valeur", &["--id", "motdepasse"]);
    assert_eq!(issue(&v), (1, MOT_DE_PASSE.to_string()));
    assert!(v.sortie.is_empty(), "{:?}", v.lignes());
    let e = viser(&profil, "valeur", &["--id", "motdepasse", "--egale", "abc"]);
    assert_eq!(issue(&e), (1, MOT_DE_PASSE.to_string()));
    assert!(e.sortie.is_empty(), "{:?}", e.lignes());

    let lus = [
        viser(&profil, "trouver", &["--id", "motdepasse"]),
        viser(
            &profil,
            "focus",
            &["--id", "motdepasse", "--attendre", "3000"],
        ),
        viser(&profil, "focus", &[]),
    ];
    for lu in &lus {
        let ligne = seule_ligne(lu);
        assert!(ligne.contains(" id=motdepasse"), "{ligne}");
        assert!(ligne.contains(" motdepasse=oui"), "{ligne}");
        assert!(!ligne.contains("abc"), "{ligne}");
        assert!(!ligne.contains("valeur="), "{ligne}");
    }
}

/// Une fenêtre qu'un autre processus fait posséder par l'application ne se lit pas : l'arbre reste
/// celui d'avant, et « Départ », que la copie porte aussi, reste seul. L'arbre d'avant se lit une
/// fois posé (`arbre_pose`) : lu sitôt `pret`, il serait l'arbre réduit de la première lecture, et
/// différerait de celui d'après sans que la copie y soit pour rien. Les deux témoins de la copie
/// ensuite : elle est possédée par l'application, et l'automatisation la montre bien sous elle,
/// sans quoi l'arbre resterait le même sans que rien ait été écarté.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn arbre_ecarte_une_fenetre_possedee_d_un_autre_processus() {
    let appli = lancer_appli(APPLI, &[]);
    let profil = Profil::neuf("possedee");
    let arbre_avant = arbre_pose(&profil);
    let depart_avant = seule_ligne(&viser(&profil, "trouver", &["--id", "depart"]));
    let fenetre = fenetre_de(&appli);
    let copie = lancer_appli(
        "CredentialUIBroker",
        &["--proprietaire", &fenetre.to_string()],
    );
    assert!(
        proprietaire_de(&copie) == Some(fenetre),
        "la copie n'est pas possédée par l'application : l'essai ne prouverait rien"
    );
    let de_la_copie = fenetre_de(&copie);
    let mut enfants = Vec::new();
    let montree = sonder(DELAI, || {
        enfants = enfants_uia(&appli);
        enfants.contains(&de_la_copie)
    });
    assert!(
        montree,
        "l'automatisation ne montre pas la copie sous l'application : l'essai ne prouverait rien \
         ({de_la_copie} parmi {enfants:?})"
    );
    let arbre_apres = lire_l_arbre(&profil);
    let (parues, disparues) = ecart(&arbre_avant, &arbre_apres);
    assert!(
        arbre_apres == arbre_avant,
        "l'arbre a changé sous la copie ; parues : {parues:?} ; disparues : {disparues:?}"
    );
    assert!(
        ligne_qui_commence(&arbre_apres, "[Button] <Départ> id=depart").is_some(),
        "{arbre_apres:?}"
    );
    let depart_apres = seule_ligne(&viser(&profil, "trouver", &["--id", "depart"]));
    assert!(depart_apres.ends_with(" rang=1"), "{depart_apres}");
    assert_eq!(depart_apres, depart_avant);
}

/// `valeur` lit le champ : `--egale` accepte la valeur tapée, la lecture unique la rend, et une
/// autre valeur sort en 2. L'essai attend la saisie avant de lire : il ne prouve pas l'attente de
/// `--egale`, que le domaine tient.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn valeur_lit_le_champ() {
    let appli = lancer_appli(APPLI, &["--focus", "champ"]);
    let profil = Profil::neuf("valeur");
    let t = viser(&profil, "taper", &["--texte", "bonjour"]);
    assert_eq!(t.code, 0, "{}", t.message());
    assert!(
        appli.attendre("\"valeur\":\"bonjour\"", DELAI),
        "{:?}",
        appli.lignes()
    );
    thread::sleep(CALME);
    assert_eq!(appli.derniere_saisie("champ").as_deref(), Some("bonjour"));
    let e = viser(
        &profil,
        "valeur",
        &["--id", "champ", "--egale", "bonjour", "--attendre", "3000"],
    );
    assert_eq!(e.code, 0, "{}", e.message());
    let v = seule_ligne(&viser(&profil, "valeur", &["--id", "champ"]));
    assert!(v.contains(" valeur=bonjour"), "{v}");
    let autre = viser(&profil, "valeur", &["--id", "champ", "--egale", "autre"]);
    assert_eq!(
        issue(&autre),
        (2, "la valeur diffère de « autre »".to_string())
    );
}

/// `--attendre` rejoue le sélecteur jusqu'à ce que l'élément arrive : « Arrivé » n'existe pas
/// d'abord, puis paraît une seconde après le clic de « Retarder ».
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn trouver_attend_un_element_qui_arrive() {
    let appli = lancer_appli(APPLI, &[]);
    let profil = Profil::neuf("arrive");
    let arrive = ["--type", "Button", "--nom", "Arrivé"];
    let absent = viser(&profil, "trouver", &arrive);
    assert_eq!(
        issue(&absent),
        (2, "aucun élément ne répond au sélecteur".to_string())
    );
    let i = viser(
        &profil,
        "invoquer",
        &["--type", "Button", "--nom", "Retarder"],
    );
    assert_eq!(issue(&i), (0, String::new()));
    attendre_le_clic(&appli, "retarder");
    let t = seule_ligne(&viser(
        &profil,
        "trouver",
        &avec(&arrive, &["--attendre", "5000"]),
    ));
    assert!(t.starts_with("[Button] <Arrivé>"), "{t}");
}

/// Lire et capturer une fenêtre d'arrière-plan ne l'activent pas : la copie garde le premier plan.
/// Le témoin : elle le tient avant les lectures, qui ont bien lu, l'arbre et le fichier le disent.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn arbre_et_capture_d_arriere_plan_laissent_le_premier_plan() {
    let _appli = lancer_appli(APPLI, &[]);
    let _autre = lancer_appli("autre", &[]);
    let profil = Profil::neuf("arriere-plan-lu");
    let a = pilote(&profil, &["activer", "--fenetre", "autre"], None);
    assert_eq!(a.code, 0, "{}", a.message());
    let avant = pilote(&profil, &["fenetres"], None);
    assert!(
        premier_plan_a(&avant, "autre"),
        "autre ne tient pas le premier plan : l'essai ne prouverait rien ; {:?}",
        avant.lignes()
    );
    let arbre = viser(&profil, "arbre", &[]);
    assert_eq!(arbre.code, 0, "{}", arbre.message());
    assert!(
        ligne_qui_commence(&arbre.lignes(), "[Button] <Départ>").is_some(),
        "{:?}",
        arbre.lignes()
    );
    let capture = capturer(&profil, "arriere.png");
    assert_eq!(capture.code, 0, "{}", capture.message());
    assert!(profil.racine.join("arriere.png").is_file());
    let apres = pilote(&profil, &["fenetres"], None);
    assert!(premier_plan_a(&apres, "autre"), "{:?}", apres.lignes());
}

/// Le pixel de `pixels`, une image RGB de `largeur` pixels de large, au point (`x`, `y`).
fn pixel(pixels: &[u8], largeur: u32, x: u32, y: u32) -> [u8; 3] {
    let rang = 3
        * (usize::try_from(y).expect("une ordonnée")
            * usize::try_from(largeur).expect("une largeur")
            + usize::try_from(x).expect("une abscisse"));
    pixels
        .get(rang..rang + 3)
        .and_then(|p| p.try_into().ok())
        .unwrap_or_else(|| panic!("le point {x},{y} est hors de l'image"))
}

/// Vérifie que le PNG `chemin` a la taille que dit la ligne `[Capture]`, et rend sa largeur et ses
/// pixels.
fn relire(chemin: &Path, ligne: &str) -> (u32, Vec<u8>) {
    let (largeur, hauteur, pixels) = image_png(chemin);
    assert_eq!(
        (largeur, hauteur),
        (nombre(ligne, "largeur"), nombre(ligne, "hauteur")),
        "{ligne}"
    );
    (largeur, pixels)
}

/// La capture prend la fenêtre retenue, jamais l'écran : sous une copie d'une autre couleur, posée
/// par-dessus elle et toujours au-dessus, le centre de la zone cliente de l'image porte la couleur
/// de l'application, pas celle de la copie. Le témoin : la copie couvre bien ce point à l'écran.
/// L'image est à l'endroit : la barre de titre est en haut, et le bloc à la place symétrique du
/// bas. Puis une seconde capture au même chemin remplace le fichier, ce que la couche seule fait :
/// le chemin porte d'abord un leurre, qui n'est pas un PNG et qui est plus long que deux images.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn capture_relue() {
    let place = ["--position", "100,100", "--taille", "800,600"];
    let appli = lancer_appli(APPLI, &avec(&["--couleur", "#3366cc"], &place));
    exiger_96_dpi(&appli);
    let autre = lancer_appli(
        "autre",
        &avec(&["--couleur", "#cc6633", "--au-dessus"], &place),
    );
    let (x, y, l, h) = zone_cliente(&appli);
    let centre = (
        x + i32::try_from(l / 2).expect("une demi-largeur"),
        y + i32::try_from(h / 2).expect("une demi-hauteur"),
    );
    let mut dessous = None;
    let couverte = sonder(DELAI, || {
        dessous = fenetre_au_point(centre.0, centre.1);
        dessous == Some(autre.pid)
    });
    assert!(
        couverte,
        "autre ne couvre pas l'application : l'essai ne prouverait rien (PID {dessous:?} sous \
         {centre:?}, autre {}, appli {})",
        autre.pid, appli.pid
    );
    let profil = Profil::neuf("capture-relue");
    let chemin = profil.racine.join("capture.png");
    let ligne = seule_ligne(&capturer(&profil, "capture.png"));
    let (largeur, pixels) = relire(&chemin, &ligne);
    let (zx, zy, zl, zh) = zone_de_la_ligne(&ligne);
    let lu = pixel(
        &pixels,
        largeur,
        u32::try_from(zx).expect("une zone dans l'image") + zl / 2,
        u32::try_from(zy).expect("une zone dans l'image") + zh / 2,
    );
    let attendu = [0x33u8, 0x66, 0xcc];
    assert!(
        lu.iter().zip(attendu).all(|(c, a)| c.abs_diff(a) <= 8),
        "le centre de la zone cliente vaut {lu:02x?}, pas {attendu:02x?} à 8 près (noir : rien \
         n'est rendu ; cc6633 : la copie du dessus) ; {ligne}"
    );
    // Une image rendue de bas en haut porterait le bloc en haut, et la barre de titre en bas.
    let milieu = largeur / 2;
    let marge = u32::try_from(zy).expect("une zone dans l'image") / 2;
    assert!(
        marge > 0,
        "aucune barre de titre au-dessus de la zone cliente : l'essai ne prouverait rien ; {ligne}"
    );
    let haut = pixel(&pixels, largeur, milieu, marge);
    let bas = pixel(
        &pixels,
        largeur,
        milieu,
        nombre(&ligne, "hauteur") - 1 - marge,
    );
    assert!(
        haut.iter().zip(attendu).any(|(c, a)| c.abs_diff(a) > 8),
        "le haut de l'image vaut {haut:02x?}, la couleur du bloc : l'image est renversée ; {ligne}"
    );
    assert!(
        bas.iter().zip(attendu).all(|(c, a)| c.abs_diff(a) <= 8),
        "le bas de l'image vaut {bas:02x?}, pas le bloc : l'essai ne prouverait rien ; {ligne}"
    );
    let premiere = fs::metadata(&chemin).expect("la première capture").len();
    let longueur = 2 * premiere + 4096;
    let leurre = vec![b'x'; usize::try_from(longueur).expect("une longueur")];
    fs::write(&chemin, &leurre).expect("écrire le leurre");
    let seconde = seule_ligne(&capturer(&profil, "capture.png"));
    relire(&chemin, &seconde);
    let apres = fs::metadata(&chemin).expect("la seconde capture").len();
    assert!(
        apres < longueur,
        "le fichier fait {apres} octets, autant que le leurre : la capture ne l'a pas tronqué"
    );
}

/// L'image est rognée au cadre de DWM, sans l'ombre ni la bordure invisible du rectangle de la
/// fenêtre, et la zone cliente se dit depuis le coin de l'image rognée. Le témoin : le rectangle de
/// la fenêtre déborde le cadre de DWM, sans quoi il n'y aurait rien à rogner.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn capture_rogne_l_ombre() {
    let appli = lancer_appli(APPLI, &[]);
    exiger_96_dpi(&appli);
    let profil = Profil::neuf("capture-rognee");
    let ligne = seule_ligne(&capturer(&profil, "rognee.png"));
    let (cx, cy, cl, ch) = cadre_dwm(&appli);
    let (zx, zy, zl, zh) = zone_cliente(&appli);
    let fenetre = rectangle(&appli);
    eprintln!(
        "fenêtre {fenetre:?}, cadre de DWM {:?}, zone cliente {:?} ; {ligne}",
        (cx, cy, cl, ch),
        (zx, zy, zl, zh)
    );
    assert!(
        fenetre.2 > cl || fenetre.3 > ch,
        "le rectangle de la fenêtre ne déborde pas le cadre : rien n'est à rogner, et l'essai ne \
         prouverait rien ({fenetre:?})"
    );
    let (largeur, hauteur, _) = image_png(&profil.racine.join("rognee.png"));
    assert_eq!((largeur, hauteur), (cl, ch), "{ligne}");
    assert_eq!(
        (nombre(&ligne, "largeur"), nombre(&ligne, "hauteur")),
        (cl, ch),
        "{ligne}"
    );
    assert_eq!(
        zone_de_la_ligne(&ligne),
        (zx - cx, zy - cy, zl, zh),
        "{ligne}"
    );
}

/// Une fenêtre réduite ne se capture pas : `PrintWindow` en rendrait une image noire. Rien ne
/// s'écrit.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn capture_refuse_une_fenetre_reduite() {
    let appli = lancer_appli(APPLI, &["--reduite"]);
    assert!(
        sonder(DELAI, || est_reduite(appli.pid)),
        "la fenêtre n'est pas réduite au départ"
    );
    let profil = Profil::neuf("capture-reduite");
    let c = capturer(&profil, "reduite.png");
    assert_eq!(
        issue(&c),
        (1, "capture refusée : fenêtre réduite".to_string())
    );
    assert!(c.sortie.is_empty(), "{:?}", c.lignes());
    assert!(!profil.racine.join("reduite.png").exists());
}

/// Gèle l'hôte de l'application par son bouton, et attend la ligne `gel`, que l'hôte écrit juste
/// avant de dormir 8 s : l'hôte ne répond plus quand elle est lue.
fn geler_l_hote(appli: &Appli, profil: &Profil) {
    let g = viser(
        profil,
        "invoquer",
        &["--type", "Button", "--nom", "Geler l'hôte"],
    );
    assert_eq!(issue(&g), (0, String::new()));
    assert!(
        appli.attendre("\"genre\":\"gel\"", DELAI),
        "{:?}",
        appli.lignes()
    );
}

/// L'hôte figé, `arbre` sort en 3 sans attendre la fin du gel : la réponse de la fenêtre se demande
/// avant toute lecture de l'automatisation, qui rendrait sinon un arbre partiel.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn arbre_d_un_hote_fige_sort_en_3() {
    let appli = lancer_appli(APPLI, &[]);
    let profil = Profil::neuf("hote-fige");
    geler_l_hote(&appli, &profil);
    let a = viser(&profil, "arbre", &[]);
    eprintln!("arbre d'un hôte figé : {} ms", a.duree.as_millis());
    assert_eq!(issue(&a), (3, NE_REPOND_PAS.to_string()));
    assert!(a.sortie.is_empty(), "{:?}", a.lignes());
    assert!(a.duree < GEL_MAX, "{:?}", a.duree);
}

/// L'hôte figé, `capture` sort en 3 de même, et n'écrit rien.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn capture_d_un_hote_fige_sort_en_3() {
    let appli = lancer_appli(APPLI, &[]);
    let profil = Profil::neuf("capture-figee");
    geler_l_hote(&appli, &profil);
    let c = capturer(&profil, "figee.png");
    eprintln!("capture d'un hôte figé : {} ms", c.duree.as_millis());
    assert_eq!(issue(&c), (3, NE_REPOND_PAS.to_string()));
    assert!(c.sortie.is_empty(), "{:?}", c.lignes());
    assert!(c.duree < GEL_MAX, "{:?}", c.duree);
    assert!(!profil.racine.join("figee.png").exists());
}

/// La page figée, l'hôte répond encore : `arbre` rend l'arbre d'avant, ligne pour ligne, que le
/// navigateur sert depuis sa copie, sans attendre la fin du gel. L'arbre d'avant se lit une fois
/// posé (`arbre_pose`). Le témoin : la page se fige 8 s à partir de son clic, sa ligne `fige`
/// partant juste avant la boucle qui la fige, et l'arbre est rendu moins de 8 s après le départ de
/// l'`invoquer` qui clique : la page était encore figée.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn arbre_d_une_page_figee_rend_l_arbre_d_avant() {
    let appli = lancer_appli(APPLI, &[]);
    let profil = Profil::neuf("page-figee");
    let avant = arbre_pose(&profil);
    let depart = Instant::now();
    let f = viser(
        &profil,
        "invoquer",
        &["--type", "Button", "--nom", "Figer la page"],
    );
    assert_eq!(issue(&f), (0, String::new()));
    assert!(
        appli.attendre("\"genre\":\"fige\"", DELAI),
        "{:?}",
        appli.lignes()
    );
    let a = viser(&profil, "arbre", &[]);
    let ecoule = depart.elapsed();
    eprintln!(
        "arbre d'une page figée : {} ms, rendu {} ms après le départ d'invoquer",
        a.duree.as_millis(),
        ecoule.as_millis()
    );
    assert_eq!(a.code, 0, "{}", a.message());
    assert!(a.duree < GEL_MAX, "{:?}", a.duree);
    let lignes = a.lignes();
    assert!(
        ligne_qui_commence(&lignes, "[Button] <Départ>").is_some(),
        "{lignes:?}"
    );
    let (parues, disparues) = ecart(&avant, &lignes);
    assert!(
        lignes == avant,
        "l'arbre de la page figée n'est pas celui d'avant ; parues : {parues:?} ; disparues : \
         {disparues:?}"
    );
    assert!(
        ecoule < GEL,
        "l'arbre est rendu {ecoule:?} après le départ d'invoquer : la page n'était peut-être plus \
         figée, et l'essai ne prouverait rien"
    );
}
