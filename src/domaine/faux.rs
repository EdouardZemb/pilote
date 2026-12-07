//! Le faux bureau des tests du domaine : il joue le poste sans fenêtre, note chaque appel dans
//! l'ordre, et se règle par ses champs publics. `avec_appli` le donne dans l'état d'un poste prêt :
//! l'application d'essai seule, au premier plan, rien qui refuse. Il réemploie les constructeurs
//! d'essai de `fenetre`, la disposition d'essai de `texte` et l'arbre d'essai d'`element`.
//!
//! Une lecture de l'automatisation qui précède son ouverture réussie pose `ordre_rompu`, puis
//! panique : `executer` rattrape la panique en 3, et `gestes::essai::x` vérifie `ordre_rompu`, si
//! bien que l'ordre se juge dans chaque test, même dans un test qui ne juge que des absences.

use crate::domaine::bureau::Bureau;
use crate::domaine::bureau::DelaisUia;
use crate::domaine::bureau::Duree;
use crate::domaine::bureau::ElementLu;
use crate::domaine::bureau::ErreurSysteme;
use crate::domaine::bureau::ErreurUia;
use crate::domaine::bureau::EtatLu;
use crate::domaine::bureau::EtatSession;
use crate::domaine::bureau::EtatVerrou;
use crate::domaine::bureau::Evenement;
use crate::domaine::bureau::FocusLu;
use crate::domaine::bureau::GesteUia;
use crate::domaine::bureau::Image;
use crate::domaine::bureau::Moment;
use crate::domaine::bureau::Point;
use crate::domaine::bureau::Produit;
use crate::domaine::bureau::Rect;
use crate::domaine::bureau::WTS_ACTIF;
use crate::domaine::bureau::WTS_DEVERROUILLE;
use crate::domaine::element::essai::arbre_d_essai;
use crate::domaine::fenetre::FenetreLue;
use crate::domaine::fenetre::IdFenetre;
use crate::domaine::fenetre::PremierPlan;
use crate::domaine::fenetre::essai::f;
use crate::domaine::fenetre::essai::p;
use crate::domaine::fenetre::essai::pp;
use crate::domaine::journal::DateLocale;
use crate::domaine::processus::Processus;
use crate::domaine::texte::Disposition;
use crate::domaine::texte::essai::DispositionEssai;
use crate::domaine::touches::vk;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::VecDeque;
use std::path::Path;
use std::path::PathBuf;

/// Une tenue des modificateurs qui ne finit jamais.
pub const TOUJOURS: Duree = Duree(u64::MAX);

/// L'instant où le temps simulé commence : ni nul, pour qu'une sonde qui lirait l'instant au lieu
/// de la durée écoulée se trompe.
pub const DEBUT: u64 = 10_000;

/// Un appel reçu par le faux bureau, dans l'ordre. `maintenant`, `date_locale`, `session` et la
/// disposition ne se notent pas : ils ne lisent ni n'agissent sur une fenêtre. `Agir` est un
/// geste, comme `Restaurer`, `Demande` et `Envoi`.
#[derive(Clone, Debug, PartialEq)]
pub enum AppelFaux {
    OuvrirJournal,
    Ajout(String),
    LireFichier(usize),
    LireEntree(usize),
    Processus,
    Fenetres,
    PremierPlan,
    EstReduite,
    PrendreVerrou(Duree),
    EtatSession,
    Niveau(Option<u32>),
    TouchesEnfoncees,
    VerrMaj,
    Restaurer(IdFenetre),
    Demande(IdFenetre),
    Envoi(Vec<Evenement>),
    Attendre(Duree),
    OuvrirUia(DelaisUia),
    LireArbre(IdFenetre),
    LireFocus,
    RelireMarquage(usize),
    LireValeur(usize),
    RelireEtat(usize),
    Agir(usize, GesteUia),
    Repond(IdFenetre, Duree),
    Capturer(IdFenetre),
    Ecrire(PathBuf),
    ZoneCliente(IdFenetre),
    FenetreSous(Point),
    BureauVirtuel,
    BoutonsInverses,
    SensibleAuDpi,
}

/// Quand Windows accorde le premier plan demandé : jamais ; à toute demande qui suit un mouvement
/// de souris nul inséré ; seulement à une demande qui suit l'Alt entourant 0xE8 inséré ; ou à toute
/// demande, même quand rien n'a été inséré avant elle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Accord {
    Jamais,
    AuMouvementNul,
    ApresAlt,
    ATouteDemande,
}

/// La réduction de la fenêtre visée : aucune ; jusqu'au premier `restaurer` ; jusqu'à ce que cette
/// durée ait passé depuis le premier `restaurer`, comme une restauration qui part sans attendre la
/// fenêtre (`ShowWindowAsync`) ; ou pour toujours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reduction {
    Aucune,
    JusquARestaurer,
    Tardive(Duree),
    Toujours,
}

/// Le faux bureau. Ses réglages sont ses champs publics ; ses appels et les lignes reçues par le
/// journal se lisent dans `appels` et `journal`.
pub struct FauxBureau {
    /// Les appels reçus, dans l'ordre.
    pub appels: Vec<AppelFaux>,
    /// Les lignes que le journal a reçues.
    pub journal: Vec<String>,
    /// Le journal ne s'ouvre pas.
    pub journal_ferme: bool,
    /// Le journal s'ouvre, mais refuse chaque ligne.
    pub ajout_rate: bool,
    /// Le journal s'ouvre, mais panique à chaque ligne : une panique de la couche Windows pendant
    /// l'écriture de la ligne finale.
    pub ajout_panique: bool,
    /// Les processus du poste.
    pub processus: Vec<Processus>,
    /// Les fenêtres de premier niveau.
    pub fenetres: Vec<FenetreLue>,
    /// La lecture des processus échoue, avec ce texte.
    pub erreur_processus: Option<ErreurSysteme>,
    /// La lecture des fenêtres échoue, avec ce texte.
    pub erreur_fenetres: Option<ErreurSysteme>,
    /// La lecture des fenêtres panique.
    pub fenetres_panique: bool,
    /// Un processus, toujours dans l'instantané, dont une fenêtre enfant ne paraît sous la fenêtre
    /// 1 qu'à partir de la deuxième lecture des fenêtres : le refus rejugé après l'activation.
    pub enfant_tardif: Option<Processus>,
    /// Les fenêtres que rend chaque lecture à partir de la deuxième, au lieu de `fenetres`.
    pub relecture: Option<Vec<FenetreLue>>,
    /// La fenêtre au premier plan.
    pub premier_plan: Option<PremierPlan>,
    /// Le premier plan qui passe à cette fenêtre juste après le n-ième envoi.
    pub vol: Option<(usize, PremierPlan)>,
    /// Le premier plan qui passe à cette fenêtre pendant la lecture de l'instantané des processus
    /// qui suit le n-ième envoi : une lecture qui prend du temps sur le vrai poste.
    pub vol_pendant_l_instantane: Option<(usize, PremierPlan)>,
    /// Quand Windows accorde le premier plan demandé.
    pub accord: Accord,
    /// La réduction de la fenêtre visée.
    pub reduction: Reduction,
    /// Ce que rend la prise du verrou des gestes.
    pub verrou: Result<EtatVerrou, ErreurSysteme>,
    /// Les faits qui disent si le poste est verrouillé.
    pub session: EtatSession,
    /// Le niveau d'intégrité de tout processus visé.
    pub niveau_cible: Option<u32>,
    /// Le niveau d'intégrité de `pilote`.
    pub niveau_pilote: Option<u32>,
    /// Les touches enfoncées avant l'activation, c'est-à-dire avant la première restauration ou la
    /// première demande du premier plan.
    pub touches_avant: Vec<u8>,
    /// Les touches enfoncées après l'activation.
    pub touches_apres: Vec<u8>,
    /// Le temps simulé pendant lequel Alt gauche reste enfoncée après l'envoi d'Alt entourant
    /// 0xE8 ; `TOUJOURS` pour ne jamais la relâcher.
    pub alt_tenue: Duree,
    /// Le nombre d'événements que chaque envoi insère au plus, dans l'ordre des envois : chaque
    /// envoi prend le premier de la file ; la file vide, `insere_au_plus` décide.
    pub insertions: VecDeque<u32>,
    /// Le nombre d'événements qu'un envoi insère au plus, la file `insertions` vide ; tous sinon.
    pub insere_au_plus: Option<u32>,
    /// Verr. Maj est allumée ; `None` : son état ne se lit pas.
    pub verr_maj: Option<bool>,
    /// Les fichiers lisibles et leurs octets ; tout autre fichier est illisible.
    pub fichiers: Vec<(PathBuf, Vec<u8>)>,
    /// Les octets de l'entrée standard ; `None` : illisible.
    pub entree: Option<Vec<u8>>,
    /// La date locale.
    pub date: DateLocale,
    /// La session de Claude Code.
    pub id_session: Option<String>,
    /// La disposition du clavier : l'AZERTY de la disposition d'essai, visible dans la crate
    /// comme elle.
    pub(crate) disposition: DispositionEssai,
    /// Le temps simulé, en millisecondes, que seul `attendre` avance.
    pub temps: u64,
    /// Les arbres que rendent les lectures de l'arbre, dans l'ordre : chaque lecture prend la tête
    /// tant qu'il en reste plus d'un, puis rend le dernier, à chaque fois. De même pour `focus`,
    /// chaque file de `valeurs`, `etats` et `zones`.
    pub arbres: VecDeque<Vec<ElementLu>>,
    /// Ce que rendent les lectures du focus.
    pub focus: VecDeque<Result<Option<FocusLu>, ErreurUia>>,
    /// Les valeurs de chaque élément, par son indice ; un élément sans file rend une valeur vide.
    pub valeurs: BTreeMap<usize, VecDeque<String>>,
    /// Les états que rendent les relectures de l'état.
    pub etats: VecDeque<EtatLu>,
    /// Les zones clientes que rendent ses lectures.
    pub zones: VecDeque<Option<Rect>>,
    /// Les indices que `relire_le_marquage` dit marqués comme mot de passe.
    pub masquees: BTreeSet<usize>,
    /// L'ouverture de l'automatisation échoue, avec cette erreur.
    pub erreur_ouverture: Option<ErreurUia>,
    /// La lecture de l'arbre échoue, avec cette erreur.
    pub erreur_arbre: Option<ErreurUia>,
    /// La relecture du marquage échoue, avec cette erreur.
    pub erreur_marquage: Option<ErreurUia>,
    /// La lecture d'une valeur échoue, avec cette erreur.
    pub erreur_valeur: Option<ErreurUia>,
    /// La relecture d'un état échoue, avec cette erreur.
    pub erreur_etat: Option<ErreurUia>,
    /// Un appel qui agit échoue, avec cette erreur, après avoir été noté.
    pub erreur_agir: Option<ErreurUia>,
    /// Une lecture de l'automatisation a précédé son ouverture réussie.
    pub ordre_rompu: bool,
    /// L'automatisation est ouverte.
    pub uia_ouverte: bool,
    /// La fenêtre visée répond.
    pub repond: bool,
    /// Ce que rend la capture.
    pub image: Result<Image, ErreurSysteme>,
    /// Les fichiers écrits, dans l'ordre, avec leurs octets.
    pub ecrits: Vec<(PathBuf, Vec<u8>)>,
    /// L'écriture d'un fichier échoue.
    pub ecriture_ratee: bool,
    /// La fenêtre de premier niveau sous tout point.
    pub sous_le_point: Option<PremierPlan>,
    /// Le bureau virtuel.
    pub virtuel: Rect,
    /// Les boutons de la souris sont inversés.
    pub inverses: bool,
    /// `pilote` est sensible au DPI de chaque écran.
    pub dpi_par_ecran: bool,
    /// Le niveau d'intégrité de certains processus, par PID, consulté avant `niveau_cible`.
    pub niveaux: Vec<(u32, Option<u32>)>,
    /// Le premier plan qui passe à cette fenêtre juste après la n-ième lecture de l'arbre.
    pub vol_apres_l_arbre: Option<(usize, PremierPlan)>,
    /// Le premier plan qui passe à cette fenêtre juste après la n-ième lecture du focus.
    pub vol_apres_le_focus: Option<(usize, PremierPlan)>,
    /// Le premier plan qui passe à cette fenêtre juste après le n-ième appel qui agit, même en
    /// erreur.
    pub vol_apres_agir: Option<(usize, PremierPlan)>,
    lectures_de_fenetres: usize,
    /// Le temps simulé du premier `restaurer`.
    restauree_a: Option<u64>,
    activee: bool,
    souris_nulle: bool,
    alt_envoyee_a: Option<u64>,
    envois_faits: usize,
    arbres_lus: usize,
    focus_lus: usize,
    agis: usize,
}

impl FauxBureau {
    /// Le poste prêt : le processus 100 « appli-essai.exe » et sa fenêtre 1 « Appli d'essai », au
    /// premier plan ; des niveaux d'intégrité égaux (0x2000) ; le bureau `Default`, la session
    /// déverrouillée et active ; le journal qui s'ouvre ; le verrou libre ; aucune touche
    /// enfoncée ; Verr. Maj éteinte ; l'AZERTY d'essai ; chaque envoi insérant tout son lot ; le
    /// premier plan accordé à toute demande qui suit un mouvement de souris nul inséré.
    /// L'automatisation lit l'arbre d'essai, le focus dans le champ 4, qui vaut « bonjour » ; la
    /// fenêtre répond ; la capture rend `image_d_essai` ; la zone cliente est à (100, 200), de
    /// 800 × 600 ; sous tout point, la fenêtre 1 ; le bureau virtuel de 1920 × 1080 ; les boutons
    /// non inversés ; `pilote` sensible au DPI de chaque écran.
    pub fn avec_appli() -> FauxBureau {
        FauxBureau {
            appels: Vec::new(),
            journal: Vec::new(),
            journal_ferme: false,
            ajout_rate: false,
            ajout_panique: false,
            processus: vec![p(100, 4, "appli-essai.exe", Some(5))],
            fenetres: vec![f(1, 100, "Appli d'essai")],
            erreur_processus: None,
            erreur_fenetres: None,
            fenetres_panique: false,
            enfant_tardif: None,
            relecture: None,
            premier_plan: Some(pp(1, 100, Vec::new())),
            vol: None,
            vol_pendant_l_instantane: None,
            accord: Accord::AuMouvementNul,
            reduction: Reduction::Aucune,
            verrou: Ok(EtatVerrou::Pris),
            session: EtatSession {
                bureau_d_entree: Some("Default".to_string()),
                drapeaux: Some(WTS_DEVERROUILLE),
                etat: Some(WTS_ACTIF),
            },
            niveau_cible: Some(0x2000),
            niveau_pilote: Some(0x2000),
            touches_avant: Vec::new(),
            touches_apres: Vec::new(),
            alt_tenue: Duree(0),
            insertions: VecDeque::new(),
            insere_au_plus: None,
            verr_maj: Some(false),
            fichiers: Vec::new(),
            entree: Some(Vec::new()),
            date: DateLocale {
                annee: 2026,
                mois: 11,
                jour: 22,
                heure: 10,
                minute: 20,
                seconde: 30,
            },
            id_session: Some("session-essai".to_string()),
            disposition: DispositionEssai::new(),
            temps: DEBUT,
            arbres: VecDeque::from([arbre_d_essai()]),
            focus: VecDeque::from([Ok(Some(FocusLu {
                pid: 100,
                motdepasse: false,
                indice: Some(4),
            }))]),
            valeurs: BTreeMap::from([(4, VecDeque::from(["bonjour".to_string()]))]),
            etats: VecDeque::new(),
            zones: VecDeque::from([Some(Rect {
                x: 100,
                y: 200,
                largeur: 800,
                hauteur: 600,
            })]),
            masquees: BTreeSet::new(),
            erreur_ouverture: None,
            erreur_arbre: None,
            erreur_marquage: None,
            erreur_valeur: None,
            erreur_etat: None,
            erreur_agir: None,
            ordre_rompu: false,
            uia_ouverte: false,
            repond: true,
            image: Ok(image_d_essai()),
            ecrits: Vec::new(),
            ecriture_ratee: false,
            sous_le_point: Some(pp(1, 100, Vec::new())),
            virtuel: Rect {
                x: 0,
                y: 0,
                largeur: 1920,
                hauteur: 1080,
            },
            inverses: false,
            dpi_par_ecran: true,
            niveaux: Vec::new(),
            vol_apres_l_arbre: None,
            vol_apres_le_focus: None,
            vol_apres_agir: None,
            lectures_de_fenetres: 0,
            restauree_a: None,
            activee: false,
            souris_nulle: false,
            alt_envoyee_a: None,
            envois_faits: 0,
            arbres_lus: 0,
            focus_lus: 0,
            agis: 0,
        }
    }

    /// Les lots envoyés, dans l'ordre.
    pub fn envois(&self) -> Vec<Vec<Evenement>> {
        self.appels
            .iter()
            .filter_map(|a| match a {
                AppelFaux::Envoi(lot) => Some(lot.clone()),
                _ => None,
            })
            .collect()
    }

    /// Note `appel`, une lecture de l'automatisation ; pose `ordre_rompu`, puis panique, si
    /// l'automatisation n'a pas été ouverte avant elle.
    fn noter_uia(&mut self, appel: AppelFaux) {
        self.appels.push(appel);
        if !self.uia_ouverte {
            self.ordre_rompu = true;
            panic!("lecture de l'automatisation avant son ouverture");
        }
    }

    /// Le premier plan qu'accorde une demande pour `id` : cette fenêtre, sous le processus que lui
    /// donne `fenetres` (0 si elle n'y est pas), sans propriétaire.
    fn premier_plan_de(&self, id: IdFenetre) -> PremierPlan {
        let pid = self
            .fenetres
            .iter()
            .find(|f| f.id == id)
            .map_or(0, |f| f.pid);
        PremierPlan {
            id,
            pid,
            proprietaires: Vec::new(),
        }
    }
}

/// La tête de `file` tant qu'elle en porte plus d'une, puis sa dernière, à chaque fois.
///
/// # Panics
///
/// Si `file` est vide : un test qui la vide la règle mal.
fn suivante<T: Clone>(file: &mut VecDeque<T>) -> T {
    if file.len() > 1
        && let Some(tete) = file.pop_front()
    {
        return tete;
    }
    file.front().cloned().expect("file du faux bureau vide")
}

/// Le premier plan de `vol`, s'il vise le n-ième appel, `n` le nombre d'appels faits.
fn vole_au(vol: Option<&(usize, PremierPlan)>, n: usize) -> Option<PremierPlan> {
    vol.filter(|(rang, _)| *rang == n).map(|(_, q)| q.clone())
}

/// L'image d'essai : 10 × 8, chaque pixel `[10, 20, 30, 0]` en BGRA sauf (2, 3), `[0, 0, 255, 0]` ;
/// la fenêtre à (100, 100), de 10 × 8 ; le cadre de DWM à (101, 100), de 8 × 7 ; la zone cliente à
/// (102, 102), de 6 × 4.
pub(crate) fn image_d_essai() -> Image {
    let (largeur, hauteur) = (10, 8);
    let mut bgra = [10, 20, 30, 0].repeat(largeur * hauteur);
    let rouge = (3 * largeur + 2) * 4;
    bgra[rouge..rouge + 4].copy_from_slice(&[0, 0, 255, 0]);
    Image {
        largeur: 10,
        hauteur: 8,
        bgra,
        fenetre: Rect {
            x: 100,
            y: 100,
            largeur: 10,
            hauteur: 8,
        },
        cadre: Some(Rect {
            x: 101,
            y: 100,
            largeur: 8,
            hauteur: 7,
        }),
        client: Some(Rect {
            x: 102,
            y: 102,
            largeur: 6,
            hauteur: 4,
        }),
    }
}

/// Les `max` premiers octets de `octets`, ou tous s'il en porte moins : une lecture bornée.
fn au_plus(octets: &[u8], max: usize) -> Vec<u8> {
    octets[..octets.len().min(max)].to_vec()
}

/// Vrai si `lot` est l'Alt entourant de l'activation : il enfonce Alt gauche et porte 0xE8.
fn est_alt_entourant(lot: &[Evenement]) -> bool {
    let porte = |cherchee: u8, relachee_cherchee: bool| {
        lot.iter().any(|e| {
            matches!(*e, Evenement::Touche { vk, relachee, .. }
                if vk == cherchee && relachee == relachee_cherchee)
        })
    };
    porte(vk::ALT_G, false) && porte(vk::SANS_EFFET, false)
}

impl Disposition for FauxBureau {
    fn scan(&mut self, unite: u16) -> i16 {
        self.disposition.scan(unite)
    }
    fn produit(&mut self, vk: u8, etat: u8) -> Produit {
        self.disposition.produit(vk, etat)
    }
    fn balayage(&mut self, vk: u8) -> u16 {
        self.disposition.balayage(vk)
    }
}

impl Bureau for FauxBureau {
    fn maintenant(&mut self) -> Moment {
        Moment(self.temps)
    }
    fn attendre(&mut self, duree: Duree) {
        self.appels.push(AppelFaux::Attendre(duree));
        self.temps = self.temps.saturating_add(duree.0);
    }
    fn date_locale(&mut self) -> DateLocale {
        self.date
    }
    fn session(&mut self) -> Option<String> {
        self.id_session.clone()
    }
    fn ouvrir_journal(&mut self) -> Result<(), ErreurSysteme> {
        self.appels.push(AppelFaux::OuvrirJournal);
        if self.journal_ferme {
            Err(ErreurSysteme("partage refusé".to_string()))
        } else {
            Ok(())
        }
    }
    fn ajouter_au_journal(&mut self, ligne: &str) -> Result<(), ErreurSysteme> {
        self.appels.push(AppelFaux::Ajout(ligne.to_string()));
        if self.ajout_panique {
            panic!("ajout au journal");
        }
        if self.ajout_rate {
            return Err(ErreurSysteme("écriture refusée".to_string()));
        }
        self.journal.push(ligne.to_string());
        Ok(())
    }
    fn lire_fichier(&mut self, chemin: &Path, max: usize) -> Result<Vec<u8>, ErreurSysteme> {
        self.appels.push(AppelFaux::LireFichier(max));
        self.fichiers
            .iter()
            .find(|(nom, _)| nom == chemin)
            .map(|(_, octets)| au_plus(octets, max))
            .ok_or_else(|| ErreurSysteme("fichier introuvable".to_string()))
    }
    fn lire_entree(&mut self, max: usize) -> Result<Vec<u8>, ErreurSysteme> {
        self.appels.push(AppelFaux::LireEntree(max));
        self.entree
            .as_deref()
            .map(|octets| au_plus(octets, max))
            .ok_or_else(|| ErreurSysteme("entrée fermée".to_string()))
    }
    fn processus(&mut self) -> Result<Vec<Processus>, ErreurSysteme> {
        self.appels.push(AppelFaux::Processus);
        if let Some(e) = &self.erreur_processus {
            return Err(e.clone());
        }
        if let Some((n, vole)) = &self.vol_pendant_l_instantane
            && *n == self.envois_faits
        {
            self.premier_plan = Some(vole.clone());
        }
        Ok(self
            .processus
            .iter()
            .chain(&self.enfant_tardif)
            .cloned()
            .collect())
    }
    fn fenetres(&mut self) -> Result<Vec<FenetreLue>, ErreurSysteme> {
        self.appels.push(AppelFaux::Fenetres);
        if self.fenetres_panique {
            panic!("lecture des fenêtres");
        }
        if let Some(e) = &self.erreur_fenetres {
            return Err(e.clone());
        }
        self.lectures_de_fenetres += 1;
        if self.lectures_de_fenetres < 2 {
            return Ok(self.fenetres.clone());
        }
        let mut lues = self
            .relecture
            .clone()
            .unwrap_or_else(|| self.fenetres.clone());
        if let Some(enfant) = &self.enfant_tardif {
            for w in lues.iter_mut().filter(|w| w.id == IdFenetre(1)) {
                w.pids_enfants.push(enfant.pid);
            }
        }
        Ok(lues)
    }
    fn premier_plan(&mut self) -> Option<PremierPlan> {
        self.appels.push(AppelFaux::PremierPlan);
        self.premier_plan.clone()
    }
    fn est_reduite(&mut self, _f: IdFenetre) -> bool {
        self.appels.push(AppelFaux::EstReduite);
        match self.reduction {
            Reduction::Aucune => false,
            Reduction::JusquARestaurer => self.restauree_a.is_none(),
            Reduction::Tardive(delai) => self
                .restauree_a
                .is_none_or(|t| self.temps < t.saturating_add(delai.0)),
            Reduction::Toujours => true,
        }
    }
    fn prendre_verrou(&mut self, delai: Duree) -> Result<EtatVerrou, ErreurSysteme> {
        self.appels.push(AppelFaux::PrendreVerrou(delai));
        self.verrou.clone()
    }
    fn etat_session(&mut self) -> EtatSession {
        self.appels.push(AppelFaux::EtatSession);
        self.session.clone()
    }
    fn niveau_integrite(&mut self, pid: Option<u32>) -> Option<u32> {
        self.appels.push(AppelFaux::Niveau(pid));
        match pid {
            Some(pid) => self
                .niveaux
                .iter()
                .find(|(p, _)| *p == pid)
                .map_or(self.niveau_cible, |(_, niveau)| *niveau),
            None => self.niveau_pilote,
        }
    }
    fn touches_enfoncees(&mut self) -> Vec<u8> {
        self.appels.push(AppelFaux::TouchesEnfoncees);
        let mut enfoncees = if self.activee {
            self.touches_apres.clone()
        } else {
            self.touches_avant.clone()
        };
        let alt_tenue = self
            .alt_envoyee_a
            .is_some_and(|envoi| self.temps < envoi.saturating_add(self.alt_tenue.0));
        if alt_tenue {
            enfoncees.push(vk::ALT_G);
        }
        enfoncees
    }
    fn verr_maj(&mut self) -> Option<bool> {
        self.appels.push(AppelFaux::VerrMaj);
        self.verr_maj
    }
    fn restaurer(&mut self, f: IdFenetre) {
        self.appels.push(AppelFaux::Restaurer(f));
        if self.restauree_a.is_none() {
            self.restauree_a = Some(self.temps);
        }
        self.activee = true;
    }
    fn demander_premier_plan(&mut self, f: IdFenetre) {
        self.appels.push(AppelFaux::Demande(f));
        self.activee = true;
        let accorde = match self.accord {
            Accord::Jamais => false,
            Accord::AuMouvementNul => self.souris_nulle,
            Accord::ApresAlt => self.alt_envoyee_a.is_some(),
            Accord::ATouteDemande => true,
        };
        if accorde {
            self.premier_plan = Some(self.premier_plan_de(f));
        }
    }
    fn envoyer(&mut self, lot: &[Evenement]) -> u32 {
        self.appels.push(AppelFaux::Envoi(lot.to_vec()));
        self.envois_faits += 1;
        let tout = u32::try_from(lot.len()).unwrap_or(u32::MAX);
        let inseres = self
            .insertions
            .pop_front()
            .or(self.insere_au_plus)
            .map_or(tout, |n| n.min(tout));
        // Un lot que `SendInput` n'insère pas en entier n'a rien fait de ce qui compte pour Windows :
        // ni le mouvement nul ni l'Alt entourant n'ouvrent alors le droit au premier plan.
        if inseres == tout {
            if lot.contains(&Evenement::SourisNulle) {
                self.souris_nulle = true;
            }
            if est_alt_entourant(lot) {
                self.alt_envoyee_a = Some(self.temps);
            }
        }
        if let Some((n, vole)) = &self.vol
            && *n == self.envois_faits
        {
            self.premier_plan = Some(vole.clone());
        }
        inseres
    }
    fn ouvrir_l_automatisation(&mut self, delais: DelaisUia) -> Result<(), ErreurUia> {
        self.appels.push(AppelFaux::OuvrirUia(delais));
        if let Some(e) = &self.erreur_ouverture {
            return Err(e.clone());
        }
        self.uia_ouverte = true;
        Ok(())
    }
    fn lire_l_arbre(&mut self, f: IdFenetre) -> Result<Vec<ElementLu>, ErreurUia> {
        self.noter_uia(AppelFaux::LireArbre(f));
        self.arbres_lus += 1;
        if let Some(q) = vole_au(self.vol_apres_l_arbre.as_ref(), self.arbres_lus) {
            self.premier_plan = Some(q);
        }
        if let Some(e) = &self.erreur_arbre {
            return Err(e.clone());
        }
        Ok(suivante(&mut self.arbres))
    }
    fn lire_le_focus(&mut self) -> Result<Option<FocusLu>, ErreurUia> {
        self.noter_uia(AppelFaux::LireFocus);
        self.focus_lus += 1;
        if let Some(q) = vole_au(self.vol_apres_le_focus.as_ref(), self.focus_lus) {
            self.premier_plan = Some(q);
        }
        suivante(&mut self.focus)
    }
    fn relire_le_marquage(&mut self, i: usize) -> Result<bool, ErreurUia> {
        self.noter_uia(AppelFaux::RelireMarquage(i));
        if let Some(e) = &self.erreur_marquage {
            return Err(e.clone());
        }
        Ok(self.masquees.contains(&i))
    }
    fn lire_la_valeur(&mut self, i: usize) -> Result<String, ErreurUia> {
        self.noter_uia(AppelFaux::LireValeur(i));
        if let Some(e) = &self.erreur_valeur {
            return Err(e.clone());
        }
        Ok(self.valeurs.get_mut(&i).map(suivante).unwrap_or_default())
    }
    fn relire_l_etat(&mut self, i: usize) -> Result<EtatLu, ErreurUia> {
        self.noter_uia(AppelFaux::RelireEtat(i));
        if let Some(e) = &self.erreur_etat {
            return Err(e.clone());
        }
        Ok(if self.etats.is_empty() {
            EtatLu::default()
        } else {
            suivante(&mut self.etats)
        })
    }
    fn agir(&mut self, i: usize, geste: GesteUia) -> Result<(), ErreurUia> {
        self.noter_uia(AppelFaux::Agir(i, geste));
        self.agis += 1;
        if let Some(q) = vole_au(self.vol_apres_agir.as_ref(), self.agis) {
            self.premier_plan = Some(q);
        }
        match &self.erreur_agir {
            Some(e) => Err(e.clone()),
            None => Ok(()),
        }
    }
    fn repond(&mut self, f: IdFenetre, delai: Duree) -> bool {
        self.appels.push(AppelFaux::Repond(f, delai));
        self.repond
    }
    fn capturer(&mut self, f: IdFenetre) -> Result<Image, ErreurSysteme> {
        self.appels.push(AppelFaux::Capturer(f));
        self.image.clone()
    }
    fn ecrire_fichier(&mut self, chemin: &Path, octets: &[u8]) -> Result<(), ErreurSysteme> {
        self.appels.push(AppelFaux::Ecrire(chemin.to_path_buf()));
        if self.ecriture_ratee {
            return Err(ErreurSysteme("écriture refusée".to_string()));
        }
        self.ecrits.push((chemin.to_path_buf(), octets.to_vec()));
        Ok(())
    }
    fn zone_cliente(&mut self, f: IdFenetre) -> Option<Rect> {
        self.appels.push(AppelFaux::ZoneCliente(f));
        if self.zones.is_empty() {
            None
        } else {
            suivante(&mut self.zones)
        }
    }
    fn fenetre_sous(&mut self, p: Point) -> Option<PremierPlan> {
        self.appels.push(AppelFaux::FenetreSous(p));
        self.sous_le_point.clone()
    }
    fn bureau_virtuel(&mut self) -> Rect {
        self.appels.push(AppelFaux::BureauVirtuel);
        self.virtuel
    }
    fn boutons_inverses(&mut self) -> bool {
        self.appels.push(AppelFaux::BoutonsInverses);
        self.inverses
    }
    fn sensible_au_dpi(&mut self) -> bool {
        self.appels.push(AppelFaux::SensibleAuDpi);
        self.dpi_par_ecran
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domaine::bureau::DelaisUia;
    use crate::domaine::bureau::EtatLu;
    use crate::domaine::bureau::GesteUia;
    use crate::domaine::bureau::Rect;
    use crate::domaine::element::ErreurUia;
    use crate::domaine::element::essai::vide;
    use crate::domaine::gestes::essai::compte;
    use std::panic::AssertUnwindSafe;
    use std::panic::catch_unwind;

    /// Le faux, l'automatisation ouverte.
    fn ouvert() -> FauxBureau {
        let mut b = FauxBureau::avec_appli();
        let delais = DelaisUia {
            connexion: Duree(2_000),
            transaction: Duree(5_000),
        };
        assert_eq!(b.ouvrir_l_automatisation(delais), Ok(()));
        b
    }

    /// Une erreur de l'automatisation d'essai.
    fn erreur() -> ErreurUia {
        ErreurUia {
            code: 0x8004_0201,
            texte: "essai : 0x80040201".into(),
        }
    }

    #[test]
    fn lecture_avant_l_ouverture_panique() {
        let mut b = FauxBureau::avec_appli();
        let r = catch_unwind(AssertUnwindSafe(|| {
            let _ = b.lire_l_arbre(IdFenetre(1));
        }));
        assert!(r.is_err());
        assert!(b.ordre_rompu);
    }
    #[test]
    fn chaque_lecture_avant_l_ouverture_panique() {
        let lectures: [fn(&mut FauxBureau); 5] = [
            |b| drop(b.lire_le_focus()),
            |b| drop(b.relire_le_marquage(4)),
            |b| drop(b.lire_la_valeur(4)),
            |b| drop(b.relire_l_etat(6)),
            |b| drop(b.agir(3, GesteUia::Invoquer)),
        ];
        for (n, lire) in lectures.into_iter().enumerate() {
            let mut b = FauxBureau::avec_appli();
            let r = catch_unwind(AssertUnwindSafe(|| lire(&mut b)));
            assert!(r.is_err(), "lecture {n}");
            assert!(b.ordre_rompu, "lecture {n}");
        }
    }
    #[test]
    fn ouverture_ratee_n_ouvre_rien() {
        let mut b = FauxBureau::avec_appli();
        b.erreur_ouverture = Some(erreur());
        let delais = DelaisUia {
            connexion: Duree(1),
            transaction: Duree(2),
        };
        assert_eq!(b.ouvrir_l_automatisation(delais), Err(erreur()));
        assert!(!b.uia_ouverte);
        assert_eq!(b.appels, vec![AppelFaux::OuvrirUia(delais)]);
        let r = catch_unwind(AssertUnwindSafe(|| drop(b.lire_le_focus())));
        assert!(r.is_err());
        assert!(b.ordre_rompu);
    }
    #[test]
    fn lectures_apres_l_ouverture_ne_rompent_rien() {
        let mut b = ouvert();
        assert!(b.uia_ouverte);
        assert_eq!(b.lire_l_arbre(IdFenetre(1)), Ok(arbre_d_essai()));
        assert_eq!(
            b.lire_le_focus(),
            Ok(Some(FocusLu {
                pid: 100,
                motdepasse: false,
                indice: Some(4)
            }))
        );
        assert_eq!(b.lire_la_valeur(4), Ok("bonjour".into()));
        assert_eq!(b.relire_l_etat(6), Ok(EtatLu::default()));
        assert_eq!(b.agir(3, GesteUia::Invoquer), Ok(()));
        assert!(!b.ordre_rompu);
        assert_eq!(
            b.appels[1..],
            [
                AppelFaux::LireArbre(IdFenetre(1)),
                AppelFaux::LireFocus,
                AppelFaux::LireValeur(4),
                AppelFaux::RelireEtat(6),
                AppelFaux::Agir(3, GesteUia::Invoquer),
            ]
        );
    }
    #[test]
    fn marquage_relu() {
        let mut b = ouvert();
        b.masquees.insert(4);
        assert_eq!(b.relire_le_marquage(4), Ok(true));
        assert_eq!(b.relire_le_marquage(3), Ok(false));
        assert!(b.appels.contains(&AppelFaux::RelireMarquage(4)));
        assert!(b.appels.contains(&AppelFaux::RelireMarquage(3)));
        b.erreur_marquage = Some(erreur());
        assert_eq!(b.relire_le_marquage(4), Err(erreur()));
    }
    #[test]
    fn arbres_successifs_puis_le_dernier() {
        let mut b = ouvert();
        b.arbres = VecDeque::from([vide(), arbre_d_essai()]);
        assert_eq!(b.lire_l_arbre(IdFenetre(1)), Ok(vide()));
        assert_eq!(b.lire_l_arbre(IdFenetre(1)), Ok(arbre_d_essai()));
        assert_eq!(b.lire_l_arbre(IdFenetre(2)), Ok(arbre_d_essai()));
        assert_eq!(
            b.appels[1..],
            [
                AppelFaux::LireArbre(IdFenetre(1)),
                AppelFaux::LireArbre(IdFenetre(1)),
                AppelFaux::LireArbre(IdFenetre(2)),
            ]
        );
        b.erreur_arbre = Some(erreur());
        assert_eq!(b.lire_l_arbre(IdFenetre(1)), Err(erreur()));
    }
    #[test]
    fn focus_successifs_puis_le_dernier() {
        let mut b = ouvert();
        let lu = FocusLu {
            pid: 7,
            motdepasse: true,
            indice: None,
        };
        b.focus = VecDeque::from([Err(erreur()), Ok(None), Ok(Some(lu))]);
        assert_eq!(b.lire_le_focus(), Err(erreur()));
        assert_eq!(b.lire_le_focus(), Ok(None));
        assert_eq!(b.lire_le_focus(), Ok(Some(lu)));
        assert_eq!(b.lire_le_focus(), Ok(Some(lu)));
    }
    #[test]
    fn valeurs_successives_puis_la_derniere() {
        let mut b = ouvert();
        b.valeurs
            .insert(4, VecDeque::from(["".to_string(), "bon".to_string()]));
        assert_eq!(b.lire_la_valeur(4), Ok(String::new()));
        assert_eq!(b.lire_la_valeur(4), Ok("bon".into()));
        assert_eq!(b.lire_la_valeur(4), Ok("bon".into()));
        assert_eq!(b.lire_la_valeur(9), Ok(String::new()));
        b.erreur_valeur = Some(erreur());
        assert_eq!(b.lire_la_valeur(4), Err(erreur()));
    }
    #[test]
    fn etats_et_zones_successifs_puis_le_dernier() {
        let mut b = ouvert();
        let x = EtatLu {
            coche: Some(0),
            choisi: None,
        };
        let y = EtatLu {
            coche: Some(1),
            choisi: Some(true),
        };
        b.etats = VecDeque::from([x, y]);
        assert_eq!(b.relire_l_etat(6), Ok(x));
        assert_eq!(b.relire_l_etat(6), Ok(y));
        assert_eq!(b.relire_l_etat(6), Ok(y));
        b.erreur_etat = Some(erreur());
        assert_eq!(b.relire_l_etat(6), Err(erreur()));
        let z1 = Rect {
            x: 1,
            y: 2,
            largeur: 3,
            hauteur: 4,
        };
        let z2 = Rect { x: -5, ..z1 };
        b.zones = VecDeque::from([Some(z1), Some(z2)]);
        assert_eq!(b.zone_cliente(IdFenetre(1)), Some(z1));
        assert_eq!(b.zone_cliente(IdFenetre(1)), Some(z2));
        assert_eq!(b.zone_cliente(IdFenetre(1)), Some(z2));
        assert_eq!(compte(&b, &AppelFaux::ZoneCliente(IdFenetre(1))), 3);
        b.zones.clear();
        assert_eq!(b.zone_cliente(IdFenetre(1)), None);
    }
    #[test]
    fn ecrire_garde_le_fichier_ou_echoue() {
        let mut b = FauxBureau::avec_appli();
        assert_eq!(b.ecrire_fichier(Path::new("c.png"), &[1, 2]), Ok(()));
        assert_eq!(b.ecrits, vec![(PathBuf::from("c.png"), vec![1, 2])]);
        assert_eq!(b.appels, vec![AppelFaux::Ecrire(PathBuf::from("c.png"))]);
        let mut b = FauxBureau::avec_appli();
        b.ecriture_ratee = true;
        assert!(b.ecrire_fichier(Path::new("c.png"), &[1, 2]).is_err());
        assert!(b.ecrits.is_empty());
    }
    #[test]
    fn agir_note_puis_echoue() {
        let mut b = ouvert();
        b.erreur_agir = Some(erreur());
        assert_eq!(b.agir(3, GesteUia::Invoquer), Err(erreur()));
        assert_eq!(
            b.appels.last(),
            Some(&AppelFaux::Agir(3, GesteUia::Invoquer))
        );
    }
    #[test]
    fn vols_apres_l_arbre_le_focus_et_agir() {
        let q = pp(9, 300, vec![]);
        let w = Some(pp(1, 100, vec![]));
        // Chaque vol vise le 2e appel de sa sorte, après deux appels de chacune des autres : un vol
        // qui compterait les appels d'une autre sorte partirait trop tôt.
        let autres = |b: &mut FauxBureau, sauf: u8| {
            for _ in 0..2 {
                if sauf != 0 {
                    let _ = b.lire_l_arbre(IdFenetre(1));
                }
                if sauf != 1 {
                    let _ = b.lire_le_focus();
                }
                if sauf != 2 {
                    let _ = b.agir(3, GesteUia::Invoquer);
                }
            }
        };
        let mut b = ouvert();
        b.vol_apres_l_arbre = Some((2, q.clone()));
        autres(&mut b, 0);
        let _ = b.lire_l_arbre(IdFenetre(1));
        assert_eq!(b.premier_plan, w);
        let _ = b.lire_l_arbre(IdFenetre(1));
        assert_eq!(b.premier_plan, Some(q.clone()));
        let mut b = ouvert();
        b.vol_apres_le_focus = Some((2, q.clone()));
        autres(&mut b, 1);
        let _ = b.lire_le_focus();
        assert_eq!(b.premier_plan, w);
        let _ = b.lire_le_focus();
        assert_eq!(b.premier_plan, Some(q.clone()));
        let mut b = ouvert();
        b.vol_apres_agir = Some((2, q.clone()));
        autres(&mut b, 2);
        b.erreur_agir = Some(erreur());
        let _ = b.agir(3, GesteUia::Focaliser);
        assert_eq!(b.premier_plan, w);
        let _ = b.agir(3, GesteUia::Focaliser);
        assert_eq!(b.premier_plan, Some(q));
    }
    #[test]
    fn niveau_d_un_pid_avant_niveau_cible() {
        let mut b = FauxBureau::avec_appli();
        b.niveaux = vec![(101, Some(0x3000))];
        assert_eq!(b.niveau_integrite(Some(101)), Some(0x3000));
        assert_eq!(b.niveau_integrite(Some(100)), Some(0x2000));
        assert_eq!(b.niveau_integrite(None), Some(0x2000));
        b.niveaux = vec![(101, None)];
        assert_eq!(b.niveau_integrite(Some(101)), None);
        assert!(b.appels.contains(&AppelFaux::Niveau(Some(101))));
    }
    #[test]
    fn capture_et_pointeur_de_l_appli() {
        let mut b = FauxBureau::avec_appli();
        assert!(b.repond(IdFenetre(1), Duree(2_000)));
        assert_eq!(b.capturer(IdFenetre(1)), Ok(image_d_essai()));
        assert_eq!(
            b.zone_cliente(IdFenetre(1)),
            Some(Rect {
                x: 100,
                y: 200,
                largeur: 800,
                hauteur: 600
            })
        );
        assert_eq!(
            b.fenetre_sous(Point { x: 5, y: 6 }),
            Some(pp(1, 100, vec![]))
        );
        assert_eq!(
            b.bureau_virtuel(),
            Rect {
                x: 0,
                y: 0,
                largeur: 1920,
                hauteur: 1080
            }
        );
        assert!(!b.boutons_inverses());
        assert!(b.sensible_au_dpi());
        assert_eq!(b.verr_maj(), Some(false));
        assert_eq!(
            b.appels,
            vec![
                AppelFaux::Repond(IdFenetre(1), Duree(2_000)),
                AppelFaux::Capturer(IdFenetre(1)),
                AppelFaux::ZoneCliente(IdFenetre(1)),
                AppelFaux::FenetreSous(Point { x: 5, y: 6 }),
                AppelFaux::BureauVirtuel,
                AppelFaux::BoutonsInverses,
                AppelFaux::SensibleAuDpi,
                AppelFaux::VerrMaj,
            ]
        );
        b.repond = false;
        b.inverses = true;
        b.dpi_par_ecran = false;
        b.sous_le_point = None;
        b.zones = VecDeque::from([None]);
        b.verr_maj = None;
        let echec = ErreurSysteme("capture".into());
        b.image = Err(echec.clone());
        assert!(!b.repond(IdFenetre(1), Duree(1)));
        assert!(b.boutons_inverses());
        assert!(!b.sensible_au_dpi());
        assert_eq!(b.fenetre_sous(Point { x: 0, y: 0 }), None);
        assert_eq!(b.zone_cliente(IdFenetre(1)), None);
        assert_eq!(b.capturer(IdFenetre(1)), Err(echec));
        assert_eq!(b.verr_maj(), None);
    }
    #[test]
    fn image_d_essai_par_ses_pixels() {
        let i = image_d_essai();
        assert_eq!((i.largeur, i.hauteur), (10, 8));
        assert_eq!(i.bgra.len(), 10 * 8 * 4);
        for y in 0..8 {
            for x in 0..10 {
                let k = (y * 10 + x) * 4;
                let attendu = if (x, y) == (2, 3) {
                    [0, 0, 255, 0]
                } else {
                    [10, 20, 30, 0]
                };
                assert_eq!(i.bgra[k..k + 4], attendu, "({x}, {y})");
            }
        }
        assert_eq!(
            i.fenetre,
            Rect {
                x: 100,
                y: 100,
                largeur: 10,
                hauteur: 8
            }
        );
        assert_eq!(
            i.cadre,
            Some(Rect {
                x: 101,
                y: 100,
                largeur: 8,
                hauteur: 7
            })
        );
        assert_eq!(
            i.client,
            Some(Rect {
                x: 102,
                y: 102,
                largeur: 6,
                hauteur: 4
            })
        );
    }
}
