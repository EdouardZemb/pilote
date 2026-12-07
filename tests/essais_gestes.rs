//! Les essais de bout en bout des gestes, contre l'application d'essai, sur le runner Windows de la
//! CI : agir par l'accessibilité (`invoquer`, `choisir`, `focaliser`, `defiler`, et `defilables`,
//! qui dit ce qui défile) et par le pointeur (`clic`, `molette`), sur une page de WebView2. Ce sont
//! les premiers essais qui exercent les appels qui agissent et la souris de la couche Windows. Ils
//! pilotent le bureau, et ne tournent jamais sur le poste (`CLAUDE.md` : la CI seule les lance).
//!
//! Un geste se prouve par l'événement que la page en écrit : son `clic`, son `change`, son `focus`,
//! son `defile`. Une lecture qui suit un geste attend d'abord cet événement, puis `CALME` ; le
//! compte d'événements qui ne doivent pas venir se fait après `CALME` ; une preuve négative a son
//! témoin, une précondition vérifiée qui la rend probante.
//!
//! Trois gestes et une lecture sont la première lecture que l'automatisation fait de la page, celle
//! dont Chromium ne sert souvent qu'un arbre réduit (LE-3 du registre) : `invoquer` (un bouton, et
//! l'élément sans Invoke, où il sort en 3), `focaliser`, `choisir` sur une case (la case, la lente
//! et la fugace), et `defilables`. Leur essai dit donc ce que la commande fait en première lecture,
//! sans dire si l'arbre y était réduit : aucun ne l'écrit. `defiler` n'y est pas essayé : il suit
//! `defilables`. Un bouton radio n'offre pas son motif dans l'arbre réduit, et `choisir` y sort en
//! 3 : l'essai du bouton radio attend d'abord que la lecture dise choisi un bouton coché au
//! chargement. `clic` et `molette` ne lisent pas l'automatisation.
//!
//! Chaque essai du pointeur commence par `exiger_96_dpi` : ses points sont des positions CSS de la
//! page, et ses comparaisons lisent la zone cliente depuis le processus des essais, qui n'est pas
//! sensible au DPI. `clic_clique_au_point` pose sa fenêtre en (100, 100) ; les autres essais qui
//! visent le bouton « Cible » ou la roulette la posent en `AILLEURS`, assez loin pour que le
//! pointeur laissé par cet essai ne soit pas sur leur bouton « Cible ». Une application qui vient
//! de naître reste parfois sous une autre fenêtre (LE-4 du registre) : l'essai du bord, dont le
//! témoin en dépend, la met d'abord au premier plan par `pilote activer`, puis exige qu'elle soit
//! la fenêtre sous son point. L'essai de la molette fait de même, sans que la cause de sa molette
//! perdue soit établie : `molette`, sorti en 0, avait lui-même jugé la fenêtre sous le point.

#![cfg(windows)]

mod commun;

use commun::Appli;
use commun::BoutonsInverses;
use commun::CALME;
use commun::DELAI;
use commun::Evenement;
use commun::Profil;
use commun::Sortie;
use commun::boutons_sont_inverses;
use commun::bureau_virtuel;
use commun::exiger_96_dpi;
use commun::fenetre_au_point;
use commun::lancer_appli;
use commun::pilote;
use commun::position_du_pointeur;
use commun::sonder;
use commun::zone_cliente;
use std::thread;

/// Le processus de l'application d'essai, que chaque geste vise.
const APPLI: &str = "appli-essai";

/// La place de la fenêtre de `clic_clique_au_point`, et sa zone cliente de 800 × 600.
const PLACE: [&str; 4] = ["--position", "100,100", "--taille", "800,600"];

/// La place de la fenêtre des autres essais qui visent le bouton « Cible » ou la roulette : la même
/// zone cliente, ailleurs à l'écran. L'écart à `PLACE`, 80 vers la droite et 40 vers le haut,
/// dépasse la moitié du bouton « Cible », de 100 × 50 : le pointeur que `clic_clique_au_point`
/// laisse au centre du sien n'est pas sur celui de cette fenêtre, et le premier clic qui suit, le
/// `--droit` de `clic_droit_et_double`, ne toucherait pas la cible s'il pressait sans déplacer le
/// pointeur. Les clics suivants partent d'un pointeur déjà sur elle : le déplacement au pixel visé,
/// seuls `clic_clique_au_point` et `clic_au_bord_du_bureau_virtuel` le prouvent pour `clic`, et
/// `molette_defile_la_roulette` pour `molette`.
const AILLEURS: [&str; 4] = ["--position", "180,60", "--taille", "800,600"];

/// Le centre du bouton « Cible », que la page pose en (300, 200), large de 100 et haut de 50, dans
/// la zone cliente.
const CIBLE: (i32, i32) = (350, 225);

/// Le point `CIBLE`, en options de `clic`.
const SUR_LA_CIBLE: [&str; 4] = ["--x", "350", "--y", "225"];

/// Le centre de la roulette, que la page pose en (300, 300), large de 200 et haute de 100, dans la
/// zone cliente.
const ROULETTE: (i32, i32) = (400, 350);

/// Le point `ROULETTE`, en options de `molette`.
const SUR_LA_ROULETTE: [&str; 4] = ["--x", "400", "--y", "350"];

/// Le refus d'un point de la zone cliente qu'une autre fenêtre recouvre.
const RECOUVERT: &str = "point recouvert par une autre fenêtre";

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

/// Exige qu'un geste soit sorti en 0 sans rien écrire, ni ligne ni message : aucun geste n'écrit
/// sur la sortie standard.
fn exiger_le_geste(s: &Sortie) {
    assert_eq!(issue(s), (0, String::new()));
    assert!(s.sortie.is_empty(), "{:?}", s.lignes());
}

/// Exige qu'une commande ait refusé ou échoué avec ce code et ce message, sans rien sur la sortie
/// standard.
fn exiger_l_arret(s: &Sortie, code: i32, message: &str) {
    assert_eq!(issue(s), (code, message.to_string()));
    assert!(s.sortie.is_empty(), "{:?}", s.lignes());
}

/// La seule ligne de la sortie standard d'une commande sortie en 0 ; panique sinon.
fn seule_ligne(s: &Sortie) -> String {
    assert_eq!(s.code, 0, "{}", s.message());
    let lignes = s.lignes();
    assert_eq!(lignes.len(), 1, "{lignes:?}");
    lignes.into_iter().next().expect("une ligne")
}

/// Les états que dit le champ `etat=` d'une ligne d'élément, séparés par des virgules ; aucun s'il
/// manque.
fn etats(ligne: &str) -> Vec<&str> {
    ligne
        .rsplit_once(" etat=")
        .map(|(_, suite)| suite.split(' ').next().unwrap_or_default())
        .map(|etats| etats.split(',').collect())
        .unwrap_or_default()
}

/// Les événements de genre `genre` que l'élément `id` de la page a écrits jusqu'ici.
fn recus(appli: &Appli, genre: &str, id: &str) -> Vec<Evenement> {
    appli
        .lire_evenements()
        .into_iter()
        .filter(|e| e.genre == genre && e.id == id)
        .collect()
}

/// Le premier événement de genre `genre` de l'élément `id`, attendu 5 s au plus ; panique, avec les
/// lignes lues, s'il ne paraît pas.
fn attendre_un(appli: &Appli, genre: &str, id: &str) -> Evenement {
    let mut lus = Vec::new();
    let paru = sonder(DELAI, || {
        lus = recus(appli, genre, id);
        !lus.is_empty()
    });
    assert!(paru, "aucun {genre} de {id} : {:?}", appli.lignes());
    lus.swap_remove(0)
}

/// Vrai si l'application a écrit un événement de genre `genre`, de quelque élément que ce soit.
fn a_ecrit(appli: &Appli, genre: &str) -> bool {
    appli.lire_evenements().iter().any(|e| e.genre == genre)
}

/// Le pourcentage que dit le dernier `defile` de l'élément `id`, s'il en a écrit un.
fn dernier_defilement(appli: &Appli, id: &str) -> Option<u32> {
    recus(appli, "defile", id)
        .last()
        .and_then(|e| e.valeur.parse().ok())
}

/// `clic` au point (`x`, `y`) de la zone cliente, avec `options`.
fn cliquer(profil: &Profil, (x, y): (i32, i32), options: &[&str]) -> Sortie {
    let (x, y) = (x.to_string(), y.to_string());
    viser(
        profil,
        "clic",
        &avec(&["--x", x.as_str(), "--y", y.as_str()], options),
    )
}

/// Le point de la zone cliente de l'application qui tombe au point d'écran `ecran`, d'après la zone
/// lue par le processus des essais ; panique s'il n'est pas dans la zone : l'essai viserait un
/// point que `pilote` refuse pour une autre raison que celle qu'il juge.
fn dans_la_zone(appli: &Appli, ecran: (i32, i32)) -> (i32, i32) {
    let (zx, zy, zl, zh) = zone_cliente(appli);
    let (x, y) = (ecran.0 - zx, ecran.1 - zy);
    let dedans = |v: i32, etendue: u32| u32::try_from(v).is_ok_and(|v| v < etendue);
    assert!(
        dedans(x, zl) && dedans(y, zh),
        "le point d'écran {ecran:?} n'est pas dans la zone cliente de {} ({zx},{zy} {zl}×{zh}) : \
         l'essai ne prouverait rien",
        appli.nom
    );
    (x, y)
}

/// Exige que la fenêtre de premier niveau sous le point d'écran `ecran` soit à `attendue`, sondé
/// 5 s au plus : une fenêtre qui vient de naître met un instant à couvrir le point. Panique avec
/// `raison` sinon.
fn exiger_la_fenetre_au_point(ecran: (i32, i32), attendue: &Appli, raison: &str) {
    let mut dessous = None;
    let la = sonder(DELAI, || {
        dessous = fenetre_au_point(ecran.0, ecran.1);
        dessous == Some(attendue.pid)
    });
    assert!(
        la,
        "{raison} : l'essai ne prouverait rien (PID {dessous:?} sous {ecran:?}, {} attendu, de PID \
         {})",
        attendue.nom, attendue.pid
    );
}

/// Met l'application au premier plan par `pilote activer`, avant un témoin qui juge sa place à
/// l'écran : une application qui vient de naître reste parfois sous une autre fenêtre (LE-4 du
/// registre), et le geste du pointeur, qui l'active lui-même, ne vient qu'après ce témoin. L'essai
/// qui l'appelle n'éprouve donc plus l'activation que son geste ferait lui-même : pour `molette`,
/// aucun essai de bout en bout ne l'éprouve tant que LE-4 est ouvert.
fn mettre_devant(profil: &Profil) {
    let a = viser(profil, "activer", &[]);
    assert_eq!(a.code, 0, "{}", a.message());
}

/// `invoquer` clique le bouton que le sélecteur désigne : la page en écrit le `clic`. Le témoin :
/// elle n'en avait écrit aucun avant.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn invoquer_un_bouton() {
    let appli = lancer_appli(APPLI, &[]);
    let profil = Profil::neuf("invoquer");
    assert!(!a_ecrit(&appli, "clic"), "{:?}", appli.lignes());
    let i = viser(
        &profil,
        "invoquer",
        &["--type", "Button", "--nom", "Départ"],
    );
    exiger_le_geste(&i);
    attendre_un(&appli, "clic", "depart");
}

/// Un élément qui n'offre pas le motif Invoke sort en 3, sans que rien parte : la page n'écrit
/// aucun `clic`.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn invoquer_un_element_sans_le_geste_sort_en_3() {
    let appli = lancer_appli(APPLI, &[]);
    let profil = Profil::neuf("sans-invoke");
    let i = viser(&profil, "invoquer", &["--id", "inerte"]);
    exiger_l_arret(
        &i,
        3,
        "échec du système : l'élément n'offre pas le motif Invoke",
    );
    thread::sleep(CALME);
    assert!(!a_ecrit(&appli, "clic"), "{:?}", appli.lignes());
}

/// La case fugace disparaît à son clic : `choisir` la bascule, puis sa sonde d'état relit un
/// élément qui n'est plus, et sort en 2. Un 3 dirait que la couche ne rend pas le code de
/// l'élément disparu. Le témoin : la page a bien reçu le clic de la bascule, si bien que le 2 vient
/// de la sonde, pas du sélecteur ; puis le sélecteur ne trouve plus la case.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn element_disparu_sort_en_2() {
    let appli = lancer_appli(APPLI, &[]);
    let profil = Profil::neuf("fugace");
    let c = viser(&profil, "choisir", &["--id", "case-fugace"]);
    eprintln!("choisir une case fugace : {} ms", c.duree.as_millis());
    exiger_l_arret(&c, 2, "l'élément a disparu");
    attendre_un(&appli, "clic", "case-fugace");
    thread::sleep(CALME);
    let t = viser(&profil, "trouver", &["--id", "case-fugace"]);
    exiger_l_arret(&t, 2, "aucun élément ne répond au sélecteur");
}

/// `choisir` coche une case décochée, et ne touche pas à une case cochée : la page écrit un seul
/// `change`, coché, et un second `choisir` n'en ajoute aucun.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn choisir_coche_une_case() {
    let appli = lancer_appli(APPLI, &[]);
    let profil = Profil::neuf("case");
    exiger_le_geste(&viser(&profil, "choisir", &["--id", "case"]));
    let change = attendre_un(&appli, "change", "case");
    assert_eq!(change.etat, "true", "{:?}", appli.lignes());
    thread::sleep(CALME);
    let t = seule_ligne(&viser(&profil, "trouver", &["--id", "case"]));
    assert!(etats(&t).contains(&"coche"), "{t}");
    exiger_le_geste(&viser(&profil, "choisir", &["--id", "case"]));
    thread::sleep(CALME);
    assert_eq!(
        recus(&appli, "change", "case").len(),
        1,
        "{:?}",
        appli.lignes()
    );
}

/// La case lente ne se coche que 300 ms après son clic : `choisir` sort en 0 sans la rebasculer.
/// La page n'a reçu qu'un clic et n'a écrit qu'un `change` ; une seconde bascule en donnerait deux
/// de chaque. Que la sonde attende l'état, c'est le domaine qui le prouve
/// (`choisir_attend_l_etat_avant_de_rebasculer`) : ici, la durée du geste s'écrit sans se juger,
/// un `choisir` qui n'attend pas ce délai, celui de la case fugace, durant déjà de 200 à 400 ms
/// sur le runner.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn choisir_attend_une_case_lente() {
    let appli = lancer_appli(APPLI, &[]);
    let profil = Profil::neuf("case-lente");
    let c = viser(&profil, "choisir", &["--id", "case-lente"]);
    eprintln!("choisir une case lente : {} ms", c.duree.as_millis());
    exiger_le_geste(&c);
    thread::sleep(CALME);
    let changes = recus(&appli, "change", "case-lente");
    assert_eq!(changes.len(), 1, "{:?}", appli.lignes());
    assert_eq!(changes[0].etat, "true", "{:?}", appli.lignes());
    assert_eq!(
        recus(&appli, "clic", "case-lente").len(),
        1,
        "{:?}",
        appli.lignes()
    );
    let t = seule_ligne(&viser(&profil, "trouver", &["--id", "case-lente"]));
    assert!(etats(&t).contains(&"coche"), "{t}");
}

/// `choisir --type RadioButton --nom <nom> --dans <groupe>`.
fn choisir_le_bouton_radio(profil: &Profil, nom: &str, groupe: &str) -> Sortie {
    viser(
        profil,
        "choisir",
        &["--type", "RadioButton", "--nom", nom, "--dans", groupe],
    )
}

/// `choisir` choisit un bouton radio, que `--dans` désigne par son groupe : la page écrit le
/// `change` de « Ronde », et la lecture le dit choisi. Puis `--dans` départage : la page porte
/// trois boutons « Toutes », un par groupe, et `--dans Taille` choisit celui du groupe du milieu,
/// et lui seul. Les témoins : l'essai a d'abord vidé les trois, en choisissant un autre bouton de
/// chaque groupe, et la lecture n'en dit plus aucun choisi ; un `choisir` sourd à `--dans`, qu'il
/// prenne le premier ou le dernier des trois, ferait donc écrire le `change` d'un autre « Toutes ».
/// Puis `--dans Forme` choisit le dernier : un `choisir` qui prendrait toujours le deuxième
/// viserait cette fois un bouton déjà choisi, qui ne reçoit rien.
///
/// Le geste ne vient pas en première lecture : Chromium n'y sert souvent qu'un arbre réduit, où un
/// bouton radio n'offre pas SelectionItem, et `choisir` y sort en 3, « l'élément n'offre ni Toggle
/// ni SelectionItem », sans rien envoyer à la page (LE-3 du registre). L'essai attend donc que la
/// lecture dise choisi le bouton « Toutes » de « Forme », coché au chargement : c'est le témoin que
/// l'arbre lu sert le choix des boutons radio. Il écrit chaque lecture faite pour cela : leur
/// nombre dit quand l'arbre se complète. Cette attente se retire le jour où le domaine couvre la
/// première lecture.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn choisir_un_bouton_radio_par_dans() {
    const TOUTES: [&str; 3] = ["couleur-toutes", "taille-toutes", "forme-toutes"];
    let appli = lancer_appli(APPLI, &[]);
    let profil = Profil::neuf("radio");
    let mut lues = Vec::new();
    let servi = sonder(DELAI, || {
        lues.push(seule_ligne(&viser(
            &profil,
            "trouver",
            &["--id", "forme-toutes"],
        )));
        lues.last().is_some_and(|l| etats(l).contains(&"choisi"))
    });
    eprintln!("le bouton coché au chargement, lecture après lecture : {lues:?}");
    assert!(
        servi,
        "la lecture ne dit pas choisi le bouton coché au chargement : l'essai ne prouverait rien"
    );
    exiger_le_geste(&choisir_le_bouton_radio(&profil, "Ronde", "Forme"));
    let change = attendre_un(&appli, "change", "forme-ronde");
    assert_eq!(change.etat, "true", "{:?}", appli.lignes());
    thread::sleep(CALME);
    let t = seule_ligne(&viser(&profil, "trouver", &["--id", "forme-ronde"]));
    assert!(etats(&t).contains(&"choisi"), "{t}");
    for (nom, groupe, id) in [
        ("Rouge", "Couleur", "couleur-rouge"),
        ("Petite", "Taille", "taille-petite"),
    ] {
        exiger_le_geste(&choisir_le_bouton_radio(&profil, nom, groupe));
        let change = attendre_un(&appli, "change", id);
        assert_eq!(change.etat, "true", "{:?}", appli.lignes());
    }
    thread::sleep(CALME);
    for id in TOUTES {
        assert!(
            recus(&appli, "change", id).is_empty(),
            "{id} : {:?}",
            appli.lignes()
        );
        let t = seule_ligne(&viser(&profil, "trouver", &["--id", id]));
        assert!(
            !etats(&t).contains(&"choisi"),
            "la lecture dit encore choisi un bouton vidé : l'essai ne prouverait rien ({t})"
        );
    }
    exiger_le_geste(&choisir_le_bouton_radio(&profil, "Toutes", "Taille"));
    let change = attendre_un(&appli, "change", "taille-toutes");
    assert_eq!(change.etat, "true", "{:?}", appli.lignes());
    thread::sleep(CALME);
    for ailleurs in ["couleur-toutes", "forme-toutes"] {
        assert!(
            recus(&appli, "change", ailleurs).is_empty(),
            "{ailleurs} : {:?}",
            appli.lignes()
        );
    }
    exiger_le_geste(&choisir_le_bouton_radio(&profil, "Toutes", "Forme"));
    let change = attendre_un(&appli, "change", "forme-toutes");
    assert_eq!(change.etat, "true", "{:?}", appli.lignes());
    thread::sleep(CALME);
    assert!(
        recus(&appli, "change", "couleur-toutes").is_empty(),
        "{:?}",
        appli.lignes()
    );
}

/// `focaliser` porte le focus sur l'élément : la page en écrit le `focus`, et `focus` le rend. Le
/// témoin : la zone ne l'avait pas avant.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn focaliser_porte_le_focus() {
    let appli = lancer_appli(APPLI, &[]);
    let profil = Profil::neuf("focaliser");
    assert!(
        recus(&appli, "focus", "zone").is_empty(),
        "{:?}",
        appli.lignes()
    );
    exiger_le_geste(&viser(&profil, "focaliser", &["--id", "zone"]));
    attendre_un(&appli, "focus", "zone");
    let attendu = viser(&profil, "focus", &["--id", "zone", "--attendre", "3000"]);
    assert_eq!(attendu.code, 0, "{}", attendu.message());
    let f = seule_ligne(&viser(&profil, "focus", &[]));
    assert!(f.starts_with("[Edit] <Zone> id=zone"), "{f}");
}

/// `defilables` nomme le cadre qui défile, et `defiler` le mène en bas sans lui donner le focus :
/// l'automatisation, laissée à son réglage, déplacerait le focus avant chaque motif. Le témoin :
/// `focaliser` le lui donne ensuite, si bien que le cadre pouvait le prendre. Un élément qui ne
/// défile pas sort en 3.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn defilables_et_defiler() {
    let appli = lancer_appli(APPLI, &[]);
    let profil = Profil::neuf("defiler");
    let d = viser(&profil, "defilables", &[]);
    eprintln!("defilables : {:?}", d.lignes());
    assert_eq!(d.code, 0, "{}", d.message());
    assert!(
        d.lignes().iter().any(|l| l.contains("<Cadre des lignes>")),
        "{:?}",
        d.lignes()
    );
    exiger_le_geste(&viser(&profil, "defiler", &["--id", "cadre", "--a", "100"]));
    let en_bas = sonder(DELAI, || {
        dernier_defilement(&appli, "cadre").is_some_and(|v| v >= 99)
    });
    assert!(en_bas, "{:?}", appli.lignes());
    thread::sleep(CALME);
    assert!(
        dernier_defilement(&appli, "cadre").is_some_and(|v| v >= 99),
        "{:?}",
        appli.lignes()
    );
    assert!(
        recus(&appli, "focus", "cadre").is_empty(),
        "défiler le cadre lui a donné le focus : {:?}",
        appli.lignes()
    );
    exiger_le_geste(&viser(&profil, "focaliser", &["--id", "cadre"]));
    attendre_un(&appli, "focus", "cadre");
    let inerte = viser(&profil, "defiler", &["--id", "inerte", "--a", "50"]);
    exiger_l_arret(
        &inerte,
        3,
        "échec du système : l'élément n'offre pas le motif Scroll",
    );
}

/// `clic` clique au point donné de la zone cliente : le bouton « Cible » écrit son `clic`, et le
/// pointeur est au point d'écran visé, au pixel près. Le témoin : il n'y était pas avant.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn clic_clique_au_point() {
    let appli = lancer_appli(APPLI, &PLACE);
    exiger_96_dpi(&appli);
    let profil = Profil::neuf("clic");
    let (zx, zy, _, _) = zone_cliente(&appli);
    let vise = (zx + CIBLE.0, zy + CIBLE.1);
    let avant = position_du_pointeur();
    assert!(
        avant != vise,
        "le pointeur est déjà au point visé, {vise:?} : l'essai ne prouverait rien"
    );
    exiger_le_geste(&viser(&profil, "clic", &SUR_LA_CIBLE));
    attendre_un(&appli, "clic", "cible");
    let apres = position_du_pointeur();
    assert_eq!(
        apres, vise,
        "le pointeur, parti de {avant:?}, n'est pas au point visé"
    );
}

/// Le point se normalise juste jusqu'au bord du bureau virtuel : sur sa dernière colonne, aux neuf
/// dixièmes de sa hauteur, le pointeur arrive au pixel visé, sur chaque axe. C'est l'essai qui
/// départage l'échelle de la normalisation (ADR-0005, « Les gestes et l'ordre des gardes ») : un
/// pixel avant dirait que Windows lit les coordonnées à l'échelle de 65 535 sur `étendue − 1`. La
/// fenêtre, de 400 × 300 et d'une seule couleur, se pose pour que ce point tombe vers le milieu de
/// sa zone cliente, quelle que soit l'épaisseur de son cadre : elle déborde le bureau. Les
/// témoins : le point est dans la zone cliente, la fenêtre de l'application, mise au premier plan,
/// est bien dessous, et le pointeur n'y était pas avant.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn clic_au_bord_du_bureau_virtuel() {
    let (vx, vy, vl, vh) = bureau_virtuel();
    let bord = (
        vx + i32::try_from(vl).expect("la largeur du bureau virtuel") - 1,
        vy + i32::try_from(u64::from(vh) * 9 / 10).expect("les neuf dixièmes de la hauteur"),
    );
    let position = format!("{},{}", bord.0 - 200, bord.1 - 150);
    let appli = lancer_appli(
        APPLI,
        &[
            "--couleur",
            "#3366cc",
            "--position",
            position.as_str(),
            "--taille",
            "400,300",
        ],
    );
    exiger_96_dpi(&appli);
    let profil = Profil::neuf("clic-au-bord");
    let point = dans_la_zone(&appli, bord);
    mettre_devant(&profil);
    exiger_la_fenetre_au_point(
        bord,
        &appli,
        "la barre des tâches ou une autre fenêtre couvre le point",
    );
    let avant = position_du_pointeur();
    eprintln!(
        "bureau virtuel {:?}, bord visé {bord:?}, zone cliente {:?}, point {point:?}, pointeur \
         avant {avant:?}",
        (vx, vy, vl, vh),
        zone_cliente(&appli)
    );
    assert!(
        avant != bord,
        "le pointeur est déjà au point visé, {bord:?} : l'essai ne prouverait rien"
    );
    exiger_le_geste(&cliquer(&profil, point, &[]));
    attendre_un(&appli, "clic", "bloc");
    let apres = position_du_pointeur();
    eprintln!("pointeur après le clic : {apres:?}");
    assert_eq!(
        apres,
        bord,
        "le pointeur n'est pas au point visé du bord du bureau virtuel {:?} : un pixel avant dit \
         l'échelle de 65 535 sur l'étendue moins un",
        (vx, vy, vl, vh)
    );
}

/// Les boutons de la souris inversés, `clic` clique encore à gauche : Windows lit les boutons de
/// `SendInput` comme les boutons physiques, et le domaine les échange. Sans cet échange, la page
/// écrirait un `droit` et aucun `clic`. Les témoins : le réglage ne se lit pas inversé avant la
/// garde, qui le remettrait d'office à l'endroit, et il se lit bien inversé avant le clic.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn boutons_inverses_cliquent_a_gauche() {
    let appli = lancer_appli(APPLI, &AILLEURS);
    exiger_96_dpi(&appli);
    let profil = Profil::neuf("boutons-inverses");
    assert!(
        !boutons_sont_inverses(),
        "les boutons de la souris sont déjà inversés : la garde ne les remettrait pas comme avant"
    );
    let _inverses = BoutonsInverses::poser();
    assert!(
        boutons_sont_inverses(),
        "les boutons de la souris ne se lisent pas inversés : l'essai ne prouverait rien"
    );
    exiger_le_geste(&viser(&profil, "clic", &SUR_LA_CIBLE));
    attendre_un(&appli, "clic", "cible");
    thread::sleep(CALME);
    assert!(!a_ecrit(&appli, "droit"), "{:?}", appli.lignes());
}

/// `--droit` clique du bouton droit : la page écrit un `droit`, et aucun `clic`. `--double` fait
/// un double clic : elle écrit un `double`.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn clic_droit_et_double() {
    let appli = lancer_appli(APPLI, &AILLEURS);
    exiger_96_dpi(&appli);
    let profil = Profil::neuf("droit-et-double");
    exiger_le_geste(&viser(&profil, "clic", &avec(&SUR_LA_CIBLE, &["--droit"])));
    attendre_un(&appli, "droit", "cible");
    thread::sleep(CALME);
    assert!(!a_ecrit(&appli, "clic"), "{:?}", appli.lignes());
    exiger_le_geste(&viser(&profil, "clic", &avec(&SUR_LA_CIBLE, &["--double"])));
    attendre_un(&appli, "double", "cible");
}

/// Un point de la zone cliente qu'une autre fenêtre recouvre, toujours au-dessus, est refusé : le
/// clic irait à elle. Aucune des deux ne reçoit de clic. Les témoins : la copie couvre
/// bien ce point à l'écran, qui est dans la zone cliente de l'application ; puis un clic sur un
/// point découvert de la même fenêtre passe, et la page l'écrit.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn clic_refuse_un_point_recouvert() {
    let appli = lancer_appli(APPLI, &AILLEURS);
    exiger_96_dpi(&appli);
    let autre = lancer_appli(
        "autre",
        &[
            "--au-dessus",
            "--position",
            "700,500",
            "--taille",
            "200,150",
        ],
    );
    let profil = Profil::neuf("recouvert");
    let (ax, ay, al, ah) = zone_cliente(&autre);
    let couvert = (
        ax + i32::try_from(al / 2).expect("une demi-largeur"),
        ay + i32::try_from(ah / 2).expect("une demi-hauteur"),
    );
    let point = dans_la_zone(&appli, couvert);
    exiger_la_fenetre_au_point(couvert, &autre, "autre ne couvre pas le point");
    let c = cliquer(&profil, point, &[]);
    exiger_l_arret(&c, 1, RECOUVERT);
    thread::sleep(CALME);
    for fenetre in [&appli, &autre] {
        assert!(
            !a_ecrit(fenetre, "clic"),
            "{} : {:?}",
            fenetre.nom,
            fenetre.lignes()
        );
    }
    exiger_le_geste(&viser(&profil, "clic", &SUR_LA_CIBLE));
    attendre_un(&appli, "clic", "cible");
}

/// Un point hors de la zone cliente est refusé, avec la taille de la zone que `pilote` a lue, et
/// rien ne part : le pointeur ne bouge pas. Le témoin : il n'était pas déjà au point refusé.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn clic_hors_de_la_zone_cliente_sort_en_1() {
    let appli = lancer_appli(APPLI, &[]);
    exiger_96_dpi(&appli);
    let profil = Profil::neuf("hors-zone");
    let (zx, zy, l, h) = zone_cliente(&appli);
    let avant = position_du_pointeur();
    assert!(
        avant != (zx - 5, zy + 10),
        "le pointeur est déjà au point refusé : l'essai ne prouverait rien"
    );
    let c = cliquer(&profil, (-5, 10), &[]);
    exiger_l_arret(
        &c,
        1,
        &format!("point hors de la zone cliente : -5,10 pour {l}×{h}"),
    );
    assert_eq!(position_du_pointeur(), avant);
}

/// `molette` défile ce qui est sous le point : trois crans vers le bas font descendre la roulette,
/// trois crans vers le haut la ramènent en haut. Un cran négatif tourne vers le bas. Les témoins :
/// l'application, mise au premier plan, est la fenêtre sous le centre de la roulette, qui n'a pas
/// encore défilé ; et le pointeur, qui n'y était pas, y est après le geste.
#[ignore = "il pilote le bureau : la CI le lance"]
#[test]
fn molette_defile_la_roulette() {
    let appli = lancer_appli(APPLI, &AILLEURS);
    exiger_96_dpi(&appli);
    let profil = Profil::neuf("molette");
    let (zx, zy, _, _) = zone_cliente(&appli);
    let roulette = (zx + ROULETTE.0, zy + ROULETTE.1);
    mettre_devant(&profil);
    exiger_la_fenetre_au_point(roulette, &appli, "une autre fenêtre couvre la roulette");
    assert!(
        dernier_defilement(&appli, "roulette").is_none(),
        "{:?}",
        appli.lignes()
    );
    let avant = position_du_pointeur();
    eprintln!("la roulette en {roulette:?}, pointeur avant {avant:?}");
    assert!(
        avant != roulette,
        "le pointeur est déjà sur le point visé, {roulette:?} : l'essai ne prouverait rien"
    );
    exiger_le_geste(&viser(
        &profil,
        "molette",
        &avec(&SUR_LA_ROULETTE, &["--crans", "-3"]),
    ));
    let mut apres = position_du_pointeur();
    let la = sonder(DELAI, || {
        apres = position_du_pointeur();
        apres == roulette
    });
    assert!(
        la,
        "le pointeur, parti de {avant:?}, est en {apres:?}, pas sur la roulette"
    );
    let descendue = sonder(DELAI, || {
        dernier_defilement(&appli, "roulette").is_some_and(|v| v > 0)
    });
    assert!(descendue, "{:?}", appli.lignes());
    // Le défilement est animé : le calme le laisse finir avant de compter ses événements.
    thread::sleep(CALME);
    let en_bas = recus(&appli, "defile", "roulette").len();
    assert!(
        dernier_defilement(&appli, "roulette").is_some_and(|v| v > 0),
        "{:?}",
        appli.lignes()
    );
    exiger_le_geste(&viser(
        &profil,
        "molette",
        &avec(&SUR_LA_ROULETTE, &["--crans", "3"]),
    ));
    let remontee = sonder(DELAI, || {
        recus(&appli, "defile", "roulette").len() > en_bas
            && dernier_defilement(&appli, "roulette") == Some(0)
    });
    assert!(remontee, "{:?}", appli.lignes());
}
