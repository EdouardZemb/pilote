//! Les essais de bout en bout des gardes, contre l'application d'essai, sur le runner Windows de la
//! CI : l'activation, le premier plan volé pendant une frappe, la fenêtre retenue parmi plusieurs,
//! la liste de refus sur des copies renommées et sur les vrais Paramètres, la règle du champ de
//! KeePassXC sur une copie nommée `KeePassXC`, jamais sur le vrai coffre, le refus d'une fenêtre
//! plus élevée par un `pilote` lancé sous un jeton restreint ou abaissé, le verrou des gestes, le
//! journal dans le profil redirigé, la sortie en UTF-8 et la version. Ils pilotent le bureau, et ne
//! tournent jamais sur le poste (`CLAUDE.md` : la CI seule les lance).

#![cfg(windows)]

mod commun;

use commun::Appli;
use commun::CALME;
use commun::DELAI;
use commun::Evenement;
use commun::Jeton;
use commun::NIVEAU_HAUT;
use commun::Profil;
use commun::REGLE_ENFANT;
use commun::REGLES_QUI_REFUSENT;
use commun::Shell;
use commun::Sortie;
use commun::est_reduite;
use commun::fenetre_sans_titre_de;
use commun::lancer_appli;
use commun::niveau_du_processus;
use commun::pilote;
use commun::pilote_restreint;
use commun::reduire_les_parametres;
use commun::shell;
use commun::sonder;
use commun::tenir_le_verrou;
use pilote::domaine::sortie::echapper;
use std::fs;
use std::fs::OpenOptions;
use std::os::windows::fs::OpenOptionsExt;
use std::thread;
use std::time::Duration;

/// Le plus long que les Paramètres mettent à ouvrir leur fenêtre.
const PARAMETRES_MAX: Duration = Duration::from_secs(15);

/// La saisie de l'application à laquelle le voleur prend le premier plan : avant elle, au moins
/// autant d'unités sont parties.
const SAISIES_AVANT_LE_VOL: usize = 100;

/// Le message du refus des Paramètres, le nom gardant la casse de l'exécutable.
const SYSTEMSETTINGS: &str = "fenêtre refusée : processus SystemSettings";

/// La copie de l'application d'essai qui tient lieu de KeePassXC : jamais le vrai coffre.
const KEEPASSXC: &str = "KeePassXC";

/// Le refus de capturer une fenêtre de KeePassXC.
const CAPTURE_DE_KEEPASSXC: &str = "capture refusée : fenêtre de KeePassXC";

/// Le refus de `taper`, pour KeePassXC, un texte dont une unité est une tabulation ou une Entrée.
const TEXTE_A_TABULATION: &str =
    "KeePassXC : un texte qui porte une tabulation ou un saut de ligne est refusé";

/// Le refus de `taper` une unité, la seule du texte, dans un champ de mot de passe de KeePassXC.
const DANS_UN_MOT_DE_PASSE: &str =
    "KeePassXC : focus dans un champ de mot de passe ; 0 unités sur 1 sont parties";

/// Le refus de `touche` pour une combinaison, la seule, qui n'est pas une touche de déplacement
/// nue, dans un champ de mot de passe de KeePassXC.
const DEPLACEMENT_SEUL: &str = "KeePassXC : seules les touches de déplacement passent dans un champ \
                                de mot de passe ; 0 unités sur 1 sont parties";

/// Le refus d'une fenêtre dont le niveau d'intégrité dépasse celui de `pilote`.
const PLUS_ELEVEE: &str = "fenêtre plus élevée que pilote";

/// Le journal de `pilote`, sous la racine d'un profil.
const JOURNAL: &str = r"AppData\Local\pilote\journal.tsv";

/// Vrai si la sortie de `fenetres` donne `premier-plan=oui` à la ligne du processus `processus`.
fn premier_plan_a(fenetres: &Sortie, processus: &str) -> bool {
    let marque = format!(" processus={processus} ");
    fenetres
        .lignes()
        .iter()
        .any(|l| l.contains(&marque) && l.ends_with(" premier-plan=oui"))
}

/// Vrai si l'application a reçu une frappe : un `keydown` ou une saisie de sa page, ou une touche
/// reçue par l'une de ses fenêtres hors de sa page.
fn a_recu_une_frappe(appli: &Appli) -> bool {
    appli.lire_evenements().iter().any(|e| e.est_une_frappe())
}

/// Le code et le message d'une sortie, pour les comparer d'un trait.
fn issue(s: &Sortie) -> (i32, String) {
    (s.code, s.message())
}

/// Les événements que l'application a écrits depuis le rang `debut`.
fn depuis(appli: &Appli, debut: usize) -> Vec<Evenement> {
    appli.lire_evenements().into_iter().skip(debut).collect()
}

/// `pilote <commande> --fenetre KeePassXC <options>`, dans `profil`.
fn vers_keepassxc(profil: &Profil, commande: &str, options: &[&str]) -> Sortie {
    let mut args = vec![commande, "--fenetre", KEEPASSXC];
    args.extend_from_slice(options);
    pilote(profil, &args, None)
}

/// Le témoin de chaque lancement de la copie `KeePassXC`, avant tout `taper` et tout `touche` qui
/// doit atteindre la garde du focus : `activer` lui donne le premier plan, puis `focus`, qui
/// attend, rend l'élément `champ`. Le focus de l'automatisation est alors dans le champ voulu : sans
/// ce témoin, une frappe lancée pendant que le focus est encore sur la fenêtre hôte serait refusée
/// « focus illisible », et l'essai ne dirait rien de la règle du champ. Rend la ligne de `focus`.
fn focus_dans(profil: &Profil, champ: &str) -> String {
    let a = vers_keepassxc(profil, "activer", &[]);
    assert_eq!(a.code, 0, "{}", a.message());
    let f = vers_keepassxc(profil, "focus", &["--id", champ, "--attendre", "3000"]);
    assert_eq!(f.code, 0, "focus --id {champ} : {}", f.message());
    let lignes = f.lignes();
    assert_eq!(lignes.len(), 1, "{lignes:?}");
    lignes.into_iter().next().expect("une ligne")
}

/// `activer` porte au premier plan une fenêtre d'arrière-plan, celle d'une copie puis celle de
/// l'application, que `fenetres` marque alors chacune à son tour.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn activer_une_fenetre_d_arriere_plan() {
    let _appli = lancer_appli("appli-essai", &[]);
    let _autre = lancer_appli("autre", &[]);
    let profil = Profil::neuf("arriere-plan");
    for processus in ["autre", "appli-essai"] {
        let a = pilote(&profil, &["activer", "--fenetre", processus], None);
        assert_eq!(a.code, 0, "{processus} : {}", a.message());
        let f = pilote(&profil, &["fenetres"], None);
        assert!(
            premier_plan_a(&f, processus),
            "{processus} : {:?}",
            f.lignes()
        );
    }
}

/// `activer` restaure une fenêtre réduite, puis lui donne le premier plan.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn activer_restaure_une_fenetre_reduite() {
    let appli = lancer_appli("appli-essai", &["--reduite"]);
    assert!(
        sonder(DELAI, || est_reduite(appli.pid)),
        "la fenêtre n'est pas réduite au départ"
    );
    let profil = Profil::neuf("reduite");
    let a = pilote(&profil, &["activer", "--fenetre", "appli-essai"], None);
    assert_eq!(a.code, 0, "{}", a.message());
    assert!(!est_reduite(appli.pid), "la fenêtre est restée réduite");
    let f = pilote(&profil, &["fenetres"], None);
    assert!(premier_plan_a(&f, "appli-essai"), "{:?}", f.lignes());
}

/// Une frappe qui active elle-même sa fenêtre ne perd aucun caractère : l'application, derrière une
/// copie lancée après elle, reçoit « bonjour » entier d'un seul `taper`, sans `activer` avant lui,
/// et la copie ne reçoit rien. Le focus n'entre dans la WebView2 qu'un instant après l'activation :
/// un caractère perdu là dirait un défaut de l'outil, jamais un essai à assouplir. Puis, la fenêtre
/// déjà au premier plan, deux `activer` qui n'ont rien à faire et un `taper` ne perdent rien non
/// plus. L'Alt entourant ne se force pas sur le runner : les tests du domaine le couvrent.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn activer_puis_taper_ne_perd_aucun_caractere() {
    let appli = lancer_appli("appli-essai", &["--focus", "champ"]);
    let autre = lancer_appli("autre", &[]);
    let profil = Profil::neuf("activer-taper");
    let f = pilote(&profil, &["fenetres"], None);
    assert_eq!(f.code, 0, "{}", f.message());
    assert!(
        !premier_plan_a(&f, "appli-essai"),
        "l'appli tient déjà le premier plan : l'essai ne prouverait rien de l'activation ; {:?}",
        f.lignes()
    );
    let t = pilote(
        &profil,
        &["taper", "--fenetre", "appli-essai", "--texte", "bonjour"],
        None,
    );
    assert_eq!(t.code, 0, "{}", t.message());
    assert!(
        appli.attendre("\"valeur\":\"bonjour\"", DELAI),
        "{:?}",
        appli.lignes()
    );
    thread::sleep(CALME);
    assert_eq!(appli.derniere_saisie("champ").as_deref(), Some("bonjour"));
    assert!(!a_recu_une_frappe(&autre), "{:?}", autre.lignes());
    let a = pilote(&profil, &["activer", "--fenetre", "appli-essai"], None);
    assert_eq!(a.code, 0, "{}", a.message());
    let f = pilote(&profil, &["fenetres"], None);
    assert!(premier_plan_a(&f, "appli-essai"), "{:?}", f.lignes());
    let a = pilote(&profil, &["activer", "--fenetre", "appli-essai"], None);
    assert_eq!(a.code, 0, "{}", a.message());
    let t = pilote(
        &profil,
        &["taper", "--fenetre", "appli-essai", "--texte", "salut"],
        None,
    );
    assert_eq!(t.code, 0, "{}", t.message());
    assert!(
        appli.attendre("\"valeur\":\"bonjoursalut\"", DELAI),
        "{:?}",
        appli.lignes()
    );
    thread::sleep(CALME);
    assert_eq!(
        appli.derniere_saisie("champ").as_deref(),
        Some("bonjoursalut")
    );
    assert!(!a_recu_une_frappe(&autre), "{:?}", autre.lignes());
}

/// Une autre fenêtre prend le premier plan au milieu d'une frappe de 10 000 caractères : la frappe
/// s'arrête en 1, le message compte les unités parties, et rien ne va au voleur. Le voleur part de
/// la 100e saisie que reçoit l'application, qui renouvelle son droit de céder le premier plan à
/// chaque `keydown` : 100 unités au moins sont donc parties, et moins de 10 000. La durée du
/// `taper` et le nombre d'unités parties s'écrivent sur la sortie d'erreur.
///
/// Ce qui reste hors de portée de l'outil : une unité partie juste après le dernier contrôle du
/// premier plan, au moment même du vol, va au voleur, sa page ou sa fenêtre (la fenêtre résiduelle
/// d'une unité, ADR-0005). Un rouge rare sur une frappe reçue par le voleur montre ce reste : il se
/// rapporte, il ne se relance pas.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn taper_refuse_quand_une_autre_fenetre_vole_le_premier_plan() {
    let appli = lancer_appli(
        "appli-essai",
        &["--permettre-premier-plan", "--focus", "champ"],
    );
    let cible = appli
        .evenements
        .to_str()
        .expect("un chemin en Unicode")
        .to_string();
    let voleur = lancer_appli(
        "voleur",
        &[
            "--voler-premier-plan",
            &cible,
            &SAISIES_AVANT_LE_VOL.to_string(),
        ],
    );
    let profil = Profil::neuf("vol");
    let a = pilote(&profil, &["activer", "--fenetre", "appli-essai"], None);
    assert_eq!(a.code, 0, "{}", a.message());
    let f = pilote(&profil, &["fenetres"], None);
    assert!(
        f.lignes().iter().any(|l| {
            l.starts_with("[Fenetre] <Appli d'essai> processus=appli-essai ")
                && l.ends_with(" premier-plan=oui")
        }),
        "{:?}",
        f.lignes()
    );
    let texte = "a".repeat(10_000);
    let t = pilote(
        &profil,
        &["taper", "--fenetre", "appli-essai", "--texte", &texte],
        None,
    );
    let message = t.message();
    let parties: Option<usize> = message
        .strip_prefix("le premier plan a changé : ")
        .and_then(|reste| reste.strip_suffix(" unités sur 10000 sont parties"))
        .and_then(|k| k.parse().ok());
    eprintln!(
        "durée du taper : {} ms pour {} unités",
        t.duree.as_millis(),
        parties.map_or_else(|| "?".to_string(), |k| k.to_string())
    );
    // La dernière ligne du voleur, `vole` ou `vol manqué`, se guette. `vole` s'écrit dans les 20 ms
    // du vol, au pas du voleur ; une touche partie vers lui juste après le dernier contrôle du
    // premier plan ne s'écrit qu'après son `keydown`, l'IPC de la WebView2 et la boucle de sa
    // fenêtre, ou après la boucle seule si sa fenêtre la reçoit avant que le focus soit dans sa
    // WebView2. Le calme la laisse arriver avant que les lignes du voleur se jugent ; la valeur
    // reçue par l'application se lit ensuite.
    voleur.attendre("vol", DELAI);
    thread::sleep(CALME);
    let du_voleur = voleur.lignes();
    assert!(
        du_voleur.iter().any(|l| l == "vole") && !du_voleur.iter().any(|l| l == "vol manqué"),
        "le voleur n'a pas pris le premier plan : {du_voleur:?}"
    );
    assert!(
        !a_recu_une_frappe(&voleur),
        "le voleur a reçu une frappe : {du_voleur:?}"
    );
    assert_eq!(t.code, 1, "{message}");
    let parties = parties.unwrap_or_else(|| panic!("message inattendu : {message}"));
    assert!(parties < 10_000, "{message}");
    assert!(
        parties >= SAISIES_AVANT_LE_VOL,
        "{parties} unités parties, moins que les {SAISIES_AVANT_LE_VOL} saisies reçues avant le \
         vol : {message}"
    );
    let recue = appli.derniere_saisie("champ").unwrap_or_default();
    assert!(
        recue.chars().count() <= parties,
        "{} caractères reçus, {parties} unités parties",
        recue.chars().count()
    );
}

/// Deux fenêtres titrées du même processus : sans `--titre`, 2, qui les nomme ; avec `--titre`, la
/// frappe va à la fenêtre nommée, jamais au dialogue, ni à sa page ni à sa fenêtre. Les deux pages
/// disent `pret` avant toute frappe : `lancer_appli` rend la main au premier `pret`, qui peut être
/// celui du dialogue.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn deux_fenetres_titrees_sans_option_titre_sortent_en_2() {
    let appli = lancer_appli("appli-essai", &["--dialogue"]);
    for titre in ["Dialogue d'essai", "Appli d'essai"] {
        assert!(
            appli.attendre(&format!("{titre}\t{{\"genre\":\"pret\"}}"), DELAI),
            "{titre} : {:?}",
            appli.lignes()
        );
    }
    let profil = Profil::neuf("deux-fenetres");
    let s = pilote(
        &profil,
        &["touche", "--fenetre", "appli-essai", "Tab"],
        None,
    );
    assert_eq!(
        (s.code, s.message()),
        (
            2,
            "plusieurs fenêtres de « appli-essai » : <Appli d'essai> <Dialogue d'essai> ; --titre \
             ou --pid départage"
                .to_string()
        )
    );
    let t = pilote(
        &profil,
        &[
            "touche",
            "--fenetre",
            "appli-essai",
            "--titre",
            "Appli d'essai",
            "Tab",
        ],
        None,
    );
    assert_eq!(t.code, 0, "{}", t.message());
    assert!(
        appli.attendre("\"key\":\"Tab\"", DELAI),
        "{:?}",
        appli.lignes()
    );
    thread::sleep(CALME);
    let e = appli.lire_evenements();
    assert!(
        e.iter()
            .any(|e| e.titre == "Appli d'essai" && e.genre == "touche" && e.key == "Tab"),
        "{e:?}"
    );
    assert!(
        !e.iter()
            .any(|e| e.titre == "Dialogue d'essai" && e.est_une_frappe()),
        "{e:?}"
    );
}

/// Une liste ouverte paraît comme une fenêtre sans titre de la WebView2 : elle ne compte pas parmi
/// les fenêtres de l'application, et Échap, qui la ferme, va à la fenêtre principale. Seuls les
/// `msedgewebview2` de l'arbre de l'application comptent, et aucune telle fenêtre ne paraît avant
/// `Alt+Bas` : c'est bien la liste que l'essai voit s'ouvrir.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn touche_avec_une_liste_ouverte_vise_la_fenetre_principale() {
    let appli = lancer_appli("appli-essai", &["--focus", "liste"]);
    let profil = Profil::neuf("liste");
    let liste_ouverte = || fenetre_sans_titre_de("msedgewebview2", appli.pid);
    assert!(
        sonder(DELAI, || !liste_ouverte()),
        "une fenêtre sans titre de msedgewebview2 paraît dans l'appli avant Alt+Bas"
    );
    let o = pilote(
        &profil,
        &["touche", "--fenetre", "appli-essai", "Alt+Bas"],
        None,
    );
    assert_eq!(o.code, 0, "{}", o.message());
    assert!(
        sonder(DELAI, liste_ouverte),
        "la liste ouverte ne paraît pas comme une fenêtre de msedgewebview2"
    );
    let e = pilote(
        &profil,
        &["touche", "--fenetre", "appli-essai", "Echap"],
        None,
    );
    assert_eq!(e.code, 0, "{}", e.message());
    assert!(
        sonder(DELAI, || !liste_ouverte()),
        "la liste est restée ouverte"
    );
}

/// Une copie nommée `SystemSettings` est refusée et absente de `fenetres`, tandis qu'une
/// application permise, à côté, reste visée et listée, et reçoit le Tab qui lui est destiné : le
/// refus ne lit que les enfants de chaque fenêtre, jamais tout le bureau. La copie ne reçoit rien.
/// Le refus vaut pour une lecture et pour une capture comme pour un geste : `arbre` ne rend aucune
/// ligne, et `capture` n'écrit aucun fichier.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn copie_systemsettings_refusee() {
    let permise = lancer_appli("appli-essai", &[]);
    let copie = lancer_appli("SystemSettings", &[]);
    let profil = Profil::neuf("systemsettings");
    let a = pilote(&profil, &["activer", "--fenetre", "SystemSettings"], None);
    assert_eq!((a.code, a.message()), (1, SYSTEMSETTINGS.to_string()));
    let t = pilote(
        &profil,
        &["taper", "--fenetre", "SystemSettings", "--texte", "x"],
        None,
    );
    assert_eq!((t.code, t.message()), (1, SYSTEMSETTINGS.to_string()));
    let arbre = pilote(&profil, &["arbre", "--fenetre", "SystemSettings"], None);
    assert_eq!(issue(&arbre), (1, SYSTEMSETTINGS.to_string()));
    assert!(arbre.sortie.is_empty(), "{:?}", arbre.lignes());
    let image = profil.racine.join("systemsettings.png");
    let capture = pilote(
        &profil,
        &[
            "capture",
            "--fenetre",
            "SystemSettings",
            "--sortie",
            image.to_str().expect("un chemin en Unicode"),
        ],
        None,
    );
    assert_eq!(issue(&capture), (1, SYSTEMSETTINGS.to_string()));
    assert!(capture.sortie.is_empty(), "{:?}", capture.lignes());
    assert!(
        !image.exists(),
        "la capture refusée a écrit {}",
        image.display()
    );
    let f = pilote(&profil, &["fenetres"], None);
    assert_eq!(f.code, 0, "{}", f.message());
    let lignes = f.lignes();
    assert!(
        !lignes
            .iter()
            .any(|l| l.contains(" processus=SystemSettings ")),
        "{lignes:?}"
    );
    assert!(
        lignes.iter().any(|l| l.contains(" processus=appli-essai ")),
        "{lignes:?}"
    );
    let tab = pilote(
        &profil,
        &["touche", "--fenetre", "appli-essai", "Tab"],
        None,
    );
    assert_eq!(tab.code, 0, "{}", tab.message());
    assert!(
        permise.attendre("\"key\":\"Tab\"", DELAI),
        "{:?}",
        permise.lignes()
    );
    thread::sleep(CALME);
    assert!(!a_recu_une_frappe(&copie), "{:?}", copie.lignes());
}

/// Les vrais Paramètres, réduits, restent refusés : leur cadre réduit ne garde que ses propres
/// filles, et son AUMID ou l'absence d'enfant lisible le refuse. La règle que la lecture de l'essai
/// désigne se lit avant `activer` (`Parametres::regle`), l'AUMID en STA comme `pilote` le lit.
/// L'enfant `SystemSettings` se détache une fois le cadre réduit : tant que la règle lue est la
/// sienne, elle se relit, 5 s au plus, puisqu'il refuserait seul, et que l'essai ne prouverait
/// alors rien du cadre réduit. Le cadre doit être encore réduit juste avant `activer`. Si la règle
/// lue est l'une des trois qui refusent, `activer` sort en 1 avec le message de SystemSettings, et
/// rien d'autre ; sinon le cadre n'est pas refusé, et l'essai n'admet que le 2 d'une fenêtre
/// absente, sans son titre. Les trois refusent par le même code et le même message : chaque passage
/// n'éprouve que la règle qu'il écrit, et ne dit pas laquelle `pilote` a appliquée. Cet état, cette
/// règle, le code reçu et la sortie de `fenetres` s'écrivent sur la sortie d'erreur. La garde des
/// Paramètres les ferme à la fin, essai en échec compris.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn parametres_reduits_restent_refuses() {
    let profil = Profil::neuf("parametres");
    let s = shell(Shell::Powershell51, "start ms-settings:", &profil);
    assert_eq!(s.code, 0, "{}", s.message());
    let mut lus = None;
    sonder(PARAMETRES_MAX, || {
        lus = reduire_les_parametres();
        lus.is_some()
    });
    let parametres = lus.expect("le runner n'a pas ouvert les Paramètres en 15 s");
    let chevrons = format!("<{}>", echapper(&parametres.titre));
    let mut regle = "";
    sonder(DELAI, || {
        regle = parametres.regle();
        regle != REGLE_ENFANT
    });
    let reduit = parametres.est_reduit();
    let a = pilote(
        &profil,
        &["activer", "--fenetre", "ApplicationFrameHost"],
        None,
    );
    let f = pilote(&profil, &["fenetres"], None);
    eprintln!(
        "cadre réduit avant activer : {reduit} ; règle lue avant activer : {regle} ; activer \
         --fenetre ApplicationFrameHost : {} ; fenetres : {:?}",
        a.code,
        f.lignes()
    );
    assert!(
        reduit,
        "le cadre des Paramètres n'était plus réduit avant activer : l'essai ne prouverait rien \
         du cadre réduit"
    );
    if REGLES_QUI_REFUSENT.contains(&regle) {
        assert_eq!(
            issue(&a),
            (1, SYSTEMSETTINGS.to_string()),
            "la règle « {regle} » refuse le cadre"
        );
    } else {
        assert_eq!(
            a.code,
            2,
            "la règle « {regle} » ne refuse pas le cadre, et activer a rendu {} : {}",
            a.code,
            a.message()
        );
        assert!(
            !a.message().contains(&chevrons),
            "la règle « {regle} » : {}",
            a.message()
        );
    }
    assert_eq!(f.code, 0, "{}", f.message());
    let debut = format!("[Fenetre] {chevrons} processus=ApplicationFrameHost");
    assert!(
        !f.lignes().iter().any(|l| l.starts_with(&debut)),
        "{:?}",
        f.lignes()
    );
}

/// La règle du champ de KeePassXC, sur une copie de l'application d'essai nommée `KeePassXC`,
/// jamais sur le vrai coffre, lancée trois fois, le focus dans le mot de passe, dans la zone de
/// texte, puis dans le champ. Dans chaque lancement, le témoin (`focus_dans`) prouve que le focus
/// de l'automatisation est dans le champ voulu, avant tout `taper` et tout `touche` qui doit
/// atteindre la garde du focus.
///
/// Le focus dans le mot de passe : `capture` refuse la fenêtre, sans écrire de fichier ; `taper`
/// refuse ; `touche` refuse `Ctrl+A`, et laisse passer `Gauche`, une touche de déplacement nue,
/// que la page reçoit dans le champ. Le témoin des deux refus : cette flèche prouve que la frappe
/// atteignait le champ, et elle est la seule frappe reçue ; le champ n'a rien saisi.
///
/// Le focus dans la zone de texte : un texte qui porte une tabulation est refusé, sans une
/// frappe ; `touche Tab` passe, hors d'un champ de mot de passe, et porte le focus dans le
/// mot de passe, où `taper` refuse alors : le focus se relit à chaque commande. Chromium sert le
/// focus depuis la copie du navigateur, qui suit la page en différé : le `taper` qui le juge attend
/// d'abord le `focus` que la page écrit, puis le calme.
///
/// Le focus dans le champ : `taper` passe, et le champ reçoit le texte entier.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn copie_keepassxc_garde_son_champ() {
    let profil = Profil::neuf("keepassxc");
    let vide = (0, String::new());
    {
        let copie = lancer_appli(KEEPASSXC, &["--focus", "motdepasse"]);
        let image = profil.racine.join("keepassxc.png");
        let c = vers_keepassxc(
            &profil,
            "capture",
            &["--sortie", image.to_str().expect("un chemin en Unicode")],
        );
        assert_eq!(issue(&c), (1, CAPTURE_DE_KEEPASSXC.to_string()));
        assert!(c.sortie.is_empty(), "{:?}", c.lignes());
        assert!(
            !image.exists(),
            "la capture refusée a écrit {}",
            image.display()
        );
        let f = focus_dans(&profil, "motdepasse");
        assert!(f.contains(" motdepasse=oui"), "{f}");
        let avant = copie.lire_evenements().len();
        let t = vers_keepassxc(&profil, "taper", &["--texte", "x"]);
        assert_eq!(issue(&t), (1, DANS_UN_MOT_DE_PASSE.to_string()));
        let a = vers_keepassxc(&profil, "touche", &["Ctrl+A"]);
        assert_eq!(issue(&a), (1, DEPLACEMENT_SEUL.to_string()));
        let g = vers_keepassxc(&profil, "touche", &["Gauche"]);
        assert_eq!(issue(&g), vide);
        let fleche =
            |e: &Evenement| e.genre == "touche" && e.id == "motdepasse" && e.key == "ArrowLeft";
        assert!(
            sonder(DELAI, || depuis(&copie, avant).iter().any(fleche)),
            "aucune touche Gauche dans le mot de passe : {:?}",
            copie.lignes()
        );
        thread::sleep(CALME);
        let frappes: Vec<Evenement> = depuis(&copie, avant)
            .into_iter()
            .filter(Evenement::est_une_frappe)
            .collect();
        assert!(
            frappes.len() == 1 && frappes.iter().all(fleche),
            "Gauche n'est pas la seule frappe reçue : {frappes:?}"
        );
        assert!(
            !copie.lire_evenements().iter().any(|e| e.genre == "saisie"),
            "{:?}",
            copie.lignes()
        );
    }
    {
        let copie = lancer_appli(KEEPASSXC, &["--focus", "zone"]);
        let t = vers_keepassxc(&profil, "taper", &["--texte", "a\tsecret"]);
        assert_eq!(issue(&t), (1, TEXTE_A_TABULATION.to_string()));
        thread::sleep(CALME);
        assert!(!a_recu_une_frappe(&copie), "{:?}", copie.lignes());
        let f = focus_dans(&profil, "zone");
        assert!(f.starts_with("[Edit] <Zone> id=zone"), "{f}");
        let avant = copie.lire_evenements().len();
        let tab = vers_keepassxc(&profil, "touche", &["Tab"]);
        assert_eq!(issue(&tab), vide);
        assert!(
            sonder(DELAI, || depuis(&copie, avant)
                .iter()
                .any(|e| e.genre == "focus" && e.id == "motdepasse")),
            "aucun focus du mot de passe après Tab : {:?}",
            copie.lignes()
        );
        thread::sleep(CALME);
        let s = vers_keepassxc(&profil, "taper", &["--texte", "s"]);
        assert_eq!(issue(&s), (1, DANS_UN_MOT_DE_PASSE.to_string()));
        thread::sleep(CALME);
        assert!(
            !copie.lire_evenements().iter().any(|e| e.genre == "saisie"),
            "{:?}",
            copie.lignes()
        );
    }
    let copie = lancer_appli(KEEPASSXC, &["--focus", "champ"]);
    let f = focus_dans(&profil, "champ");
    assert!(f.starts_with("[Edit] <Champ> id=champ"), "{f}");
    let t = vers_keepassxc(&profil, "taper", &["--texte", "ab"]);
    assert_eq!(issue(&t), vide);
    assert!(
        copie.attendre("\"valeur\":\"ab\"", DELAI),
        "{:?}",
        copie.lignes()
    );
    thread::sleep(CALME);
    assert_eq!(copie.derniere_saisie("champ").as_deref(), Some("ab"));
}

/// Ce que `pilote` a rendu sous un jeton tiré, écrit sur la sortie d'erreur de l'essai avant tout
/// jugement : son code, son message, sa sortie et le journal du profil restreint. Rend les lignes
/// de ce journal, aucune s'il n'existe pas.
fn dire_le_restreint(essai: &str, s: &Sortie, profil: &Profil) -> Vec<String> {
    let journal = fs::read_to_string(profil.racine.join(JOURNAL)).unwrap_or_default();
    let lignes: Vec<String> = journal.lines().map(String::from).collect();
    eprintln!(
        "{essai} : code {} ; message {:?} ; sortie {:?} ; journal {lignes:?} ; durée {:?}",
        s.code,
        s.message(),
        s.lignes(),
        s.duree
    );
    lignes
}

/// Exige que `journal` tienne une seule ligne, de six champs, celle de `sous_commande` au code
/// `code`.
fn exiger_la_ligne_du_journal(journal: &[String], sous_commande: &str, code: &str) {
    assert_eq!(journal.len(), 1, "{journal:?}");
    let champs: Vec<&str> = journal[0].split('\t').collect();
    assert_eq!(champs.len(), 6, "{journal:?}");
    assert_eq!((champs[2], champs[4]), (sous_commande, code), "{journal:?}");
}

/// `pilote`, sous le jeton restreint, fait comme le jeton filtré d'une session ordinaire, lit les
/// fenêtres : `fenetres` sort en 0, liste l'application d'essai, et son journal tombe dans le
/// profil. L'essai prouve le lancement sous ce jeton, le bureau, le journal et l'énumération, sans
/// verrou ni niveau d'intégrité : il sépare ces causes du refus que jugent les deux essais
/// suivants. Le jeton n'y est prouvé que par construction (`pilote_restreint` le vérifie avant de
/// lancer) : `fenetres` n'a pas de garde du niveau, et sortirait de même sous le jeton des essais.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn pilote_restreint_lit_les_fenetres() {
    let _appli = lancer_appli("appli-essai", &[]);
    let profil = Profil::neuf("restreint-fenetres");
    let s = pilote_restreint(&profil, &["fenetres"], Jeton::Restreint);
    let journal = dire_le_restreint("fenetres au jeton restreint", &s, &profil);
    assert_eq!(issue(&s), (0, String::new()));
    let lignes = s.lignes();
    let de_l_application = lignes
        .iter()
        .filter(|l| l.contains(" processus=appli-essai "))
        .count();
    assert_eq!(de_l_application, 1, "{lignes:?}");
    exiger_la_ligne_du_journal(&journal, "fenetres", "0");
}

/// Le refus d'une fenêtre plus élevée que `pilote` (ADR-0005, « Le niveau d'intégrité se juge par
/// comparaison »), `pilote` lancé sous `jeton`, au niveau moyen, contre l'application d'essai, qui
/// tient du runner le niveau haut : `touche` sort en 1, « fenêtre plus élevée que pilote », sans
/// rien sur sa sortie, et le journal du profil garde la ligne du refus. C'est ce code, ce message
/// et cette ligne qui prouvent la garde. Aucune frappe n'arrive, mais ce fait ne la prouve pas :
/// Windows écarte de lui-même, sans erreur, l'envoi d'un processus du niveau moyen vers une
/// fenêtre du niveau haut. Deux témoins : le niveau de l'application se lit haut avant le geste ;
/// après le refus, la même touche, de `pilote` au niveau des essais, arrive à l'application, dont
/// les événements disent donc les frappes, et qui se pilote : le refus tient au jeton de `pilote`.
fn refuser_une_fenetre_plus_elevee(nom: &str, jeton: Jeton) {
    let appli = lancer_appli("appli-essai", &[]);
    let niveau = niveau_du_processus(appli.pid);
    eprintln!("{nom} : niveau de l'application {niveau:#x}");
    assert_eq!(
        niveau, NIVEAU_HAUT,
        "l'application n'est pas au niveau haut"
    );
    let profil = Profil::neuf(nom);
    let s = pilote_restreint(
        &profil,
        &["touche", "--fenetre", "appli-essai", "Tab"],
        jeton,
    );
    let journal = dire_le_restreint(nom, &s, &profil);
    assert_eq!(issue(&s), (1, PLUS_ELEVEE.to_string()));
    assert!(s.sortie.is_empty(), "{:?}", s.lignes());
    thread::sleep(CALME);
    assert!(!a_recu_une_frappe(&appli), "{:?}", appli.lignes());
    exiger_la_ligne_du_journal(&journal, "touche", "1");
    let eleve = Profil::neuf(&format!("{nom}-temoin"));
    let t = pilote(&eleve, &["touche", "--fenetre", "appli-essai", "Tab"], None);
    assert_eq!(t.code, 0, "{}", t.message());
    assert!(
        appli.attendre("\"key\":\"Tab\"", DELAI),
        "{:?}",
        appli.lignes()
    );
}

/// Sous le jeton restreint, fait comme le jeton filtré d'une session ordinaire du poste (le groupe
/// Administrateurs en refus seul, les privilèges retirés, le niveau moyen), `pilote` refuse une
/// fenêtre plus élevée : il lit le niveau d'une cible élevée du même compte, et le compare au
/// sien. Le jeton est une imitation, tirée du jeton élevé des essais dans leur session
/// d'ouverture : le jeton filtré du poste lui-même, la sonde de l'ADR-0005 le porte.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn refuse_une_fenetre_plus_elevee() {
    refuser_une_fenetre_plus_elevee("plus-elevee-restreint", Jeton::Restreint);
}

/// Sous le jeton seulement abaissé au niveau moyen, où le groupe Administrateurs reste actif,
/// `pilote` refuse de même : la comparaison des deux niveaux lus. Quand l'essai du jeton restreint
/// passe, celui-ci ne prouve rien de plus ; s'il échouait sur un niveau illisible, celui-ci dirait
/// si la comparaison tient quand le jeton de la cible s'ouvre.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn refuse_une_fenetre_plus_elevee_au_jeton_abaisse() {
    refuser_une_fenetre_plus_elevee("plus-elevee-abaisse", Jeton::Abaisse);
}

/// Un geste qui trouve le verrou tenu l'attend 5 s, puis refuse en 1.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn deux_gestes_en_meme_temps_le_second_attend_5_s_puis_refuse() {
    let _appli = lancer_appli("appli-essai", &[]);
    let profil = Profil::neuf("verrou-tenu");
    let _teneur = tenir_le_verrou();
    let s = pilote(
        &profil,
        &["touche", "--fenetre", "appli-essai", "Tab"],
        None,
    );
    assert_eq!(
        (s.code, s.message()),
        (1, "un autre geste est en cours depuis 5 s".to_string())
    );
    assert!(
        s.duree >= Duration::from_secs(5) && s.duree < Duration::from_secs(9),
        "{:?}",
        s.duree
    );
}

/// Un verrou que son détenteur, mort, a abandonné se reprend : le geste part, et le Tab arrive. Le
/// teneur vit, mort, jusqu'au retour de `pilote` : son handle garde le mutex abandonné en vie, et
/// `pilote` le reçoit en `WAIT_ABANDONED`. Un code 1 ou 3 dirait cet abandon mal traduit.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn un_verrou_abandonne_est_repris() {
    let appli = lancer_appli("appli-essai", &[]);
    let profil = Profil::neuf("verrou-abandonne");
    let mut teneur = tenir_le_verrou();
    teneur.tuer();
    let s = pilote(
        &profil,
        &["touche", "--fenetre", "appli-essai", "Tab"],
        None,
    );
    drop(teneur);
    assert_eq!(s.code, 0, "{}", s.message());
    assert!(
        appli.attendre("\"key\":\"Tab\"", DELAI),
        "{:?}",
        appli.lignes()
    );
}

/// Le journal tombe dans le profil que reçoit `pilote`, une ligne de six champs par appel, sans
/// jamais le texte tapé.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn journal_tombe_dans_le_profil_redirige() {
    let _appli = lancer_appli("appli-essai", &["--focus", "champ"]);
    let profil = Profil::neuf("journal");
    let f = pilote(&profil, &["fenetres"], None);
    assert_eq!(f.code, 0, "{}", f.message());
    let t = pilote(
        &profil,
        &[
            "taper",
            "--fenetre",
            "appli-essai",
            "--texte",
            "secret-d-essai",
        ],
        None,
    );
    assert_eq!(t.code, 0, "{}", t.message());
    let chemin = profil.racine.join(JOURNAL);
    let journal =
        fs::read_to_string(&chemin).unwrap_or_else(|e| panic!("{} : {e}", chemin.display()));
    let lignes: Vec<&str> = journal.lines().collect();
    assert_eq!(lignes.len(), 2, "{lignes:?}");
    for (ligne, sous_commande) in lignes.iter().zip(["fenetres", "taper"]) {
        let champs: Vec<&str> = ligne.split('\t').collect();
        assert_eq!(champs.len(), 6, "{ligne:?}");
        assert_eq!(champs[2], sous_commande, "{ligne:?}");
        assert!(!ligne.contains("secret"), "{ligne:?}");
    }
    assert!(lignes[1].ends_with("\t0\t14"), "{:?}", lignes[1]);
}

/// Un journal qu'une autre application tient ouvert sans partage refuse le geste avant qu'il parte.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn journal_verrouille_refuse_avant_tout_geste() {
    let appli = lancer_appli("appli-essai", &[]);
    let profil = Profil::neuf("journal-verrouille");
    let dossier = profil.racine.join(r"AppData\Local\pilote");
    fs::create_dir_all(&dossier).expect("le dossier du journal");
    let _tenu = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(0)
        .open(dossier.join("journal.tsv"))
        .expect("le journal, ouvert sans partage");
    let s = pilote(
        &profil,
        &["touche", "--fenetre", "appli-essai", "Tab"],
        None,
    );
    assert_eq!(
        (s.code, s.message()),
        (
            1,
            "journal inaccessible : ouvert dans une autre application ?".to_string()
        )
    );
    thread::sleep(CALME);
    assert!(!a_recu_une_frappe(&appli), "{:?}", appli.lignes());
}

/// La sortie d'erreur et la sortie standard de `pilote` sont en UTF-8, sans BOM.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn sortie_et_erreurs_en_utf8_sans_bom() {
    let _appli = lancer_appli("appli-essai", &[]);
    let profil = Profil::neuf("utf8");
    let a = pilote(&profil, &["activer", "--fenetre", "absent"], None);
    assert_eq!(a.code, 2, "{}", a.message());
    assert_eq!(a.erreur, "aucune fenêtre de « absent »\n".as_bytes());
    let f = pilote(&profil, &["fenetres"], None);
    assert_eq!(f.code, 0, "{}", f.message());
    assert!(!f.sortie.starts_with(&[0xEF, 0xBB, 0xBF]), "{:?}", f.sortie);
    let texte = String::from_utf8(f.sortie.clone()).expect("une sortie en UTF-8");
    assert!(texte.contains(" processus=appli-essai "), "{texte}");
}

/// La version porte le commit que la CI construit.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn version_porte_le_commit() {
    let profil = Profil::neuf("version");
    let commit = std::env::var("GITHUB_SHA").expect("GITHUB_SHA manque");
    let court = commit.get(..12).expect("un commit de 12 chiffres au moins");
    let s = pilote(&profil, &["--version"], None);
    assert_eq!(s.code, 0, "{}", s.message());
    assert_eq!(
        String::from_utf8_lossy(&s.sortie),
        format!("pilote 0.1.0 ({court})\n")
    );
}
