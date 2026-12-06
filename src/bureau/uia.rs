//! L'automatisation de Windows : son client (`CUIAutomation8`) et ses délais, la requête de cache,
//! l'arbre d'une fenêtre lu d'un seul tenant, le focus du système, le marquage et la valeur relus en
//! courant, l'état relu, et les appels qui agissent (ADR-0005, « Ce qu'on lit reste dans la fenêtre
//! retenue » et « Les valeurs secrètes ne sortent jamais »).
//!
//! Rien ne se décide ici : chaque fonction lit ou agit, et rend ce que Windows a rendu. Une absence
//! (un motif non offert, aucun enfant, aucun focus) arrive en erreur de code `HRESULT(0)`, que
//! `present` rend en `None` ; toute autre erreur devient une `ErreurUia`, que le domaine classe. Le
//! cache ne porte la valeur d'aucun élément : elle ne se lit qu'en courant, par `lire_la_valeur`,
//! que le domaine n'appelle qu'après avoir relu le marquage de l'élément.
//!
//! Une lecture ratée du marquage de mot de passe (`CachedIsPassword`, `CurrentIsPassword`), du
//! processus (`CachedProcessId`, `CurrentProcessId`) ou de la fenêtre native
//! (`CachedNativeWindowHandle`) fait échouer la lecture entière : jamais « pas un mot de passe »,
//! le processus 0 ni « pas une fenêtre » par défaut, que le domaine prendrait pour un fait lu.
//!
//! Les objets de l'automatisation naissent et meurent sur le fil de `lancer`, où COM est initialisé
//! en MTA (`src/lib.rs`) : `BureauWindows`, qui les tient, n'en sort pas.

use crate::domaine::bureau::DelaisUia;
use crate::domaine::bureau::Duree;
use crate::domaine::bureau::ElementLu;
use crate::domaine::bureau::ErreurUia;
use crate::domaine::bureau::EtatLu;
use crate::domaine::bureau::FocusLu;
use crate::domaine::bureau::GesteUia;
use crate::domaine::element::Defile;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::CLSCTX_INPROC_SERVER;
use windows::Win32::System::Com::CoCreateInstance;
use windows::Win32::UI::Accessibility::CUIAutomation8;
use windows::Win32::UI::Accessibility::ConnectionRecoveryBehaviorOptions_Disabled;
use windows::Win32::UI::Accessibility::IUIAutomation;
use windows::Win32::UI::Accessibility::IUIAutomation2;
use windows::Win32::UI::Accessibility::IUIAutomation6;
use windows::Win32::UI::Accessibility::IUIAutomationCacheRequest;
use windows::Win32::UI::Accessibility::IUIAutomationElement;
use windows::Win32::UI::Accessibility::IUIAutomationElement2;
use windows::Win32::UI::Accessibility::IUIAutomationExpandCollapsePattern;
use windows::Win32::UI::Accessibility::IUIAutomationInvokePattern;
use windows::Win32::UI::Accessibility::IUIAutomationScrollPattern;
use windows::Win32::UI::Accessibility::IUIAutomationSelectionItemPattern;
use windows::Win32::UI::Accessibility::IUIAutomationTogglePattern;
use windows::Win32::UI::Accessibility::IUIAutomationValuePattern;
use windows::Win32::UI::Accessibility::TreeScope_Subtree;
use windows::Win32::UI::Accessibility::UIA_AcceleratorKeyPropertyId;
use windows::Win32::UI::Accessibility::UIA_AccessKeyPropertyId;
use windows::Win32::UI::Accessibility::UIA_AutomationIdPropertyId;
use windows::Win32::UI::Accessibility::UIA_ClassNamePropertyId;
use windows::Win32::UI::Accessibility::UIA_ControlTypePropertyId;
use windows::Win32::UI::Accessibility::UIA_ExpandCollapseExpandCollapseStatePropertyId;
use windows::Win32::UI::Accessibility::UIA_ExpandCollapsePatternId;
use windows::Win32::UI::Accessibility::UIA_InvokePatternId;
use windows::Win32::UI::Accessibility::UIA_IsEnabledPropertyId;
use windows::Win32::UI::Accessibility::UIA_IsPasswordPropertyId;
use windows::Win32::UI::Accessibility::UIA_LiveSettingPropertyId;
use windows::Win32::UI::Accessibility::UIA_NamePropertyId;
use windows::Win32::UI::Accessibility::UIA_NativeWindowHandlePropertyId;
use windows::Win32::UI::Accessibility::UIA_PATTERN_ID;
use windows::Win32::UI::Accessibility::UIA_PROPERTY_ID;
use windows::Win32::UI::Accessibility::UIA_ProcessIdPropertyId;
use windows::Win32::UI::Accessibility::UIA_ScrollHorizontallyScrollablePropertyId;
use windows::Win32::UI::Accessibility::UIA_ScrollPatternId;
use windows::Win32::UI::Accessibility::UIA_ScrollPatternNoScroll;
use windows::Win32::UI::Accessibility::UIA_ScrollVerticallyScrollablePropertyId;
use windows::Win32::UI::Accessibility::UIA_SelectionItemIsSelectedPropertyId;
use windows::Win32::UI::Accessibility::UIA_SelectionItemPatternId;
use windows::Win32::UI::Accessibility::UIA_TogglePatternId;
use windows::Win32::UI::Accessibility::UIA_ToggleToggleStatePropertyId;
use windows::Win32::UI::Accessibility::UIA_ValueIsReadOnlyPropertyId;
use windows::Win32::UI::Accessibility::UIA_ValuePatternId;
use windows::core::BSTR;
use windows::core::Error;
use windows::core::Interface;

/// Les propriétés que la requête de cache porte, lues ensuite par les accesseurs `Cached…` : aucune
/// n'est la valeur d'un élément.
const PROPRIETES: [UIA_PROPERTY_ID; 17] = [
    UIA_ControlTypePropertyId,
    UIA_NamePropertyId,
    UIA_AutomationIdPropertyId,
    UIA_ClassNamePropertyId,
    UIA_AcceleratorKeyPropertyId,
    UIA_AccessKeyPropertyId,
    UIA_LiveSettingPropertyId,
    UIA_IsPasswordPropertyId,
    UIA_IsEnabledPropertyId,
    UIA_ProcessIdPropertyId,
    UIA_NativeWindowHandlePropertyId,
    UIA_ToggleToggleStatePropertyId,
    UIA_ExpandCollapseExpandCollapseStatePropertyId,
    UIA_SelectionItemIsSelectedPropertyId,
    UIA_ValueIsReadOnlyPropertyId,
    UIA_ScrollVerticallyScrollablePropertyId,
    UIA_ScrollHorizontallyScrollablePropertyId,
];

/// Les motifs que la requête de cache porte, pour que `GetCachedPatternAs` les rende sans retour au
/// fournisseur.
const MOTIFS: [UIA_PATTERN_ID; 6] = [
    UIA_InvokePatternId,
    UIA_TogglePatternId,
    UIA_SelectionItemPatternId,
    UIA_ValuePatternId,
    UIA_ScrollPatternId,
    UIA_ExpandCollapsePatternId,
];

/// `E_INVALIDARG` : le code d'un indice hors de la dernière lecture de l'arbre.
const INDICE_HORS_DE_L_ARBRE: u32 = 0x8007_0057;

/// `E_UNEXPECTED` : le code d'une lecture demandée avant l'ouverture de l'automatisation, ce que
/// le domaine ne fait pas.
const NON_OUVERTE: u32 = 0x8000_FFFF;

/// Le client de l'automatisation, sa requête de cache, et les éléments de la dernière lecture de
/// l'arbre, dans l'ordre de la liste rendue au domaine, qui les nomme par leur indice.
pub struct Automatisation {
    client: IUIAutomation,
    requete: IUIAutomationCacheRequest,
    elements: Vec<IUIAutomationElement>,
}

/// L'erreur de l'appel `appel` : son code, le `HRESULT` lu en `u32`, et son texte, « <appel> :
/// 0x<code> », en huit chiffres hexadécimaux majuscules, suivi de « : <message> » si Windows en
/// donne un non vide ; ou « <appel> : rien rendu » pour `HRESULT(0)`, dont le message de Windows
/// dirait « l'opération a réussi ». Le message est celui de l'erreur que COM a laissée sur le fil,
/// s'il y en a une, sinon celui de `FormatMessage` pour le code. Le code s'écrit toujours :
/// `FormatMessage` n'a aucun texte pour certains codes de l'automatisation, et en prête à d'autres
/// un qui n'est pas le leur.
fn erreur(appel: &str, e: &Error) -> ErreurUia {
    let code = e.code().0 as u32;
    let message = e.message();
    let texte = if code == 0 {
        format!("{appel} : rien rendu")
    } else if message.is_empty() {
        format!("{appel} : 0x{code:08X}")
    } else {
        format!("{appel} : 0x{code:08X} : {message}")
    };
    ErreurUia { code, texte }
}

/// Ce que rend l'appel `appel`, `None` pour l'erreur de code `HRESULT(0)` : c'est ainsi que la
/// crate `windows` rend un pointeur nul sous un `S_OK`, la forme que l'automatisation donne à une
/// absence (un motif non offert, aucun enfant, aucun focus). Toute autre erreur reste une erreur.
fn present<T>(appel: &str, lu: windows::core::Result<T>) -> Result<Option<T>, ErreurUia> {
    match lu {
        Ok(valeur) => Ok(Some(valeur)),
        Err(e) if e.code().0 == 0 => Ok(None),
        Err(e) => Err(erreur(appel, &e)),
    }
}

/// L'erreur d'une lecture de l'automatisation demandée avant son ouverture, par `appel`, la
/// méthode du trait `Bureau` : « <appel> : automatisation non ouverte ».
pub fn non_ouverte(appel: &str) -> ErreurUia {
    ErreurUia {
        code: NON_OUVERTE,
        texte: format!("{appel} : automatisation non ouverte"),
    }
}

/// Un délai du domaine, en millisecondes, tel que l'automatisation le prend ; le plus long qu'elle
/// admette s'il n'y tenait pas.
fn millisecondes(delai: Duree) -> u32 {
    u32::try_from(delai.0).unwrap_or(u32::MAX)
}

/// Le texte d'une chaîne de l'automatisation, vide si elle est nulle.
fn texte(chaine: &BSTR) -> String {
    String::from_utf16_lossy(chaine)
}

/// Le motif `id` de `element`, pris dans le cache, `None` si l'élément ne l'offre pas.
fn motif<T: Interface>(
    element: &IUIAutomationElement,
    id: UIA_PATTERN_ID,
) -> Result<Option<T>, ErreurUia> {
    // SAFETY: `element` est une interface vivante, que la crate tient par une référence comptée,
    // appelée sur le fil où COM est initialisé ; `T` est l'interface du motif `id`, que chaque
    // appelant nomme avec lui, et la crate passe son IID à l'appel.
    present("GetCachedPatternAs", unsafe {
        element.GetCachedPatternAs::<T>(id)
    })
}

/// Le motif `id` de `element`, pris dans le cache, pour un appel qui l'exige : son absence est une
/// erreur, « rien rendu », que le domaine dit en échec du système. Il ne demande en effet un geste,
/// une valeur ou un état que d'un élément dont l'arbre lu dit qu'il offre le motif.
fn motif_exige<T: Interface>(
    element: &IUIAutomationElement,
    id: UIA_PATTERN_ID,
) -> Result<T, ErreurUia> {
    // SAFETY: comme pour `motif`.
    unsafe { element.GetCachedPatternAs::<T>(id) }.map_err(|e| erreur("GetCachedPatternAs", &e))
}

/// Ouvre le client de l'automatisation (`CUIAutomation8`), pose ses délais, coupe `AutoSetFocus`
/// (sans quoi chaque motif déplacerait le focus avant d'agir) et, là où `IUIAutomation6` existe, la
/// reprise de connexion ; puis bâtit la requête de cache : tout le sous-arbre, le filtre par
/// défaut, celui de la vue de contrôle, `PROPRIETES` et `MOTIFS`.
pub fn ouvrir(delais: DelaisUia) -> Result<Automatisation, ErreurUia> {
    // SAFETY: COM est initialisé sur ce fil (`lancer`) ; le CLSID est une constante de la crate,
    // qui vit le temps de l'appel ; chaque interface obtenue est tenue par la crate, et chaque
    // appel ne prend que des valeurs simples.
    unsafe {
        let client: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| erreur("CoCreateInstance", &e))?;
        let reglages: IUIAutomation2 = client.cast().map_err(|e| erreur("IUIAutomation2", &e))?;
        reglages
            .SetConnectionTimeout(millisecondes(delais.connexion))
            .map_err(|e| erreur("SetConnectionTimeout", &e))?;
        reglages
            .SetTransactionTimeout(millisecondes(delais.transaction))
            .map_err(|e| erreur("SetTransactionTimeout", &e))?;
        reglages
            .SetAutoSetFocus(false)
            .map_err(|e| erreur("SetAutoSetFocus", &e))?;
        // `IUIAutomation6` manque avant Windows 10 1809 : la reprise de connexion n'y existe pas,
        // et il n'y a rien à couper.
        if let Ok(reprise) = client.cast::<IUIAutomation6>() {
            reprise
                .SetConnectionRecoveryBehavior(ConnectionRecoveryBehaviorOptions_Disabled)
                .map_err(|e| erreur("SetConnectionRecoveryBehavior", &e))?;
        }
        let requete = client
            .CreateCacheRequest()
            .map_err(|e| erreur("CreateCacheRequest", &e))?;
        requete
            .SetTreeScope(TreeScope_Subtree)
            .map_err(|e| erreur("SetTreeScope", &e))?;
        for propriete in PROPRIETES {
            requete
                .AddProperty(propriete)
                .map_err(|e| erreur("AddProperty", &e))?;
        }
        for motif in MOTIFS {
            requete
                .AddPattern(motif)
                .map_err(|e| erreur("AddPattern", &e))?;
        }
        Ok(Automatisation {
            client,
            requete,
            elements: Vec::new(),
        })
    }
}

impl Automatisation {
    /// Les éléments de la vue de contrôle sous la fenêtre `w`, `w` en tête, en ordre de document :
    /// une seule requête de cache (`ElementFromHandleBuildCache`), puis le cache parcouru en
    /// profondeur d'abord (`GetCachedChildren`), sans autre appel au fournisseur. Les éléments lus
    /// sont gardés, dans l'ordre de la liste rendue ; une lecture ratée n'en garde aucun, si bien
    /// qu'aucun indice d'une lecture d'avant ne nomme plus rien.
    pub fn lire_l_arbre(&mut self, w: HWND) -> Result<Vec<ElementLu>, ErreurUia> {
        self.elements.clear();
        // SAFETY: le client et la requête sont des interfaces vivantes de ce fil ; une fenêtre qui
        // n'existe plus rend une erreur.
        let racine = unsafe { self.client.ElementFromHandleBuildCache(w, &self.requete) }
            .map_err(|e| erreur("ElementFromHandleBuildCache", &e))?;
        let mut lus = Vec::new();
        let mut gardes = Vec::new();
        // La pile porte chaque élément à lire avec l'indice de son parent ; les enfants s'empilent
        // à l'envers, pour sortir dans leur ordre : un parent précède ainsi ses enfants, et chaque
        // sous-arbre finit avant le suivant. Une pile, et non la récursion : la profondeur d'une
        // page ne borne rien.
        let mut pile = vec![(racine, None)];
        while let Some((element, parent)) = pile.pop() {
            let indice = lus.len();
            lus.push(lire_l_element(&element, parent)?);
            pile.extend(
                enfants(&element)?
                    .into_iter()
                    .rev()
                    .map(|enfant| (enfant, Some(indice))),
            );
            gardes.push(element);
        }
        self.elements = gardes;
        Ok(lus)
    }

    /// Le focus du système (`GetFocusedElement`), `None` s'il n'y en a aucun : son processus et
    /// son marquage, lus en courant, et son indice parmi les éléments gardés (`CompareElements`),
    /// `None` s'il n'en est pas un. Une erreur de `CurrentProcessId` ou de `CurrentIsPassword` fait
    /// échouer la lecture : jamais le processus 0 ni « pas un mot de passe » par défaut. Une
    /// comparaison qui échoue ne dit ni « c'est lui » ni « ce n'est pas lui » : si un élément gardé
    /// égale le focus, c'est son indice, quoi qu'aient rendu les comparaisons d'avant, celle d'un
    /// élément disparu depuis la lecture de l'arbre comprise ; si aucun ne l'égale et qu'une
    /// comparaison a échoué, l'indice ne s'est pas lu, et la première erreur fait échouer la
    /// lecture, jamais « hors de l'arbre » par défaut.
    pub fn lire_le_focus(&self) -> Result<Option<FocusLu>, ErreurUia> {
        // SAFETY: le client, le focus rendu et les éléments gardés sont des interfaces vivantes de
        // ce fil.
        unsafe {
            let Some(focus) = present("GetFocusedElement", self.client.GetFocusedElement())? else {
                return Ok(None);
            };
            let pid = focus
                .CurrentProcessId()
                .map_err(|e| erreur("CurrentProcessId", &e))?;
            let motdepasse = focus
                .CurrentIsPassword()
                .map_err(|e| erreur("CurrentIsPassword", &e))?;
            let mut indice = None;
            let mut ratee = None;
            for (i, garde) in self.elements.iter().enumerate() {
                match self.client.CompareElements(&focus, garde) {
                    Ok(egal) if egal.as_bool() => {
                        indice = Some(i);
                        break;
                    }
                    Ok(_) => {}
                    Err(e) => {
                        ratee.get_or_insert(e);
                    }
                }
            }
            if let (None, Some(e)) = (indice, &ratee) {
                return Err(erreur("CompareElements", e));
            }
            Ok(Some(FocusLu {
                pid: pid as u32,
                motdepasse: motdepasse.as_bool(),
                indice,
            }))
        }
    }

    /// Le marquage courant de l'élément `i` (`CurrentIsPassword`) : une erreur reste une erreur,
    /// jamais « pas un mot de passe » par défaut.
    pub fn relire_le_marquage(&self, i: usize) -> Result<bool, ErreurUia> {
        let element = self.element(i, "relire_le_marquage")?;
        // SAFETY: l'élément gardé est une interface vivante de ce fil.
        unsafe { element.CurrentIsPassword() }
            .map(|marque| marque.as_bool())
            .map_err(|e| erreur("CurrentIsPassword", &e))
    }

    /// La valeur courante de l'élément `i` : son motif Value, pris dans le cache, puis
    /// `CurrentValue`, lue chez le fournisseur. Le domaine ne l'appelle qu'après avoir relu le
    /// marquage de l'élément, et jamais pour un élément marqué.
    pub fn lire_la_valeur(&self, i: usize) -> Result<String, ErreurUia> {
        let element = self.element(i, "lire_la_valeur")?;
        let motif: IUIAutomationValuePattern = motif_exige(element, UIA_ValuePatternId)?;
        // SAFETY: le motif est une interface vivante de ce fil.
        unsafe { motif.CurrentValue() }
            .map(|valeur| texte(&valeur))
            .map_err(|e| erreur("CurrentValue", &e))
    }

    /// L'état courant de l'élément `i` : `CurrentToggleState` et `CurrentIsSelected` de ses motifs
    /// en cache, `None` pour un motif qu'il n'offre pas.
    pub fn relire_l_etat(&self, i: usize) -> Result<EtatLu, ErreurUia> {
        let element = self.element(i, "relire_l_etat")?;
        // SAFETY: les motifs sont des interfaces vivantes de ce fil.
        unsafe {
            let coche = motif::<IUIAutomationTogglePattern>(element, UIA_TogglePatternId)?
                .map(|m| m.CurrentToggleState())
                .transpose()
                .map_err(|e| erreur("CurrentToggleState", &e))?
                .map(|etat| etat.0);
            let choisi =
                motif::<IUIAutomationSelectionItemPattern>(element, UIA_SelectionItemPatternId)?
                    .map(|m| m.CurrentIsSelected())
                    .transpose()
                    .map_err(|e| erreur("CurrentIsSelected", &e))?
                    .map(|choisi| choisi.as_bool());
            Ok(EtatLu { coche, choisi })
        }
    }

    /// Fait le geste sur l'élément `i` : `SetFocus`, ou l'appel du motif en cache que le geste
    /// nomme (`Invoke`, `Toggle`, `Select`, `SetScrollPercent` vertical, l'horizontal laissé où il
    /// est). L'erreur de l'appel revient telle quelle au domaine, qui la classe.
    pub fn agir(&self, i: usize, geste: GesteUia) -> Result<(), ErreurUia> {
        let element = self.element(i, "agir")?;
        // SAFETY: l'élément gardé et ses motifs sont des interfaces vivantes de ce fil ; les appels
        // ne prennent que des valeurs simples.
        unsafe {
            match geste {
                GesteUia::Focaliser => element.SetFocus().map_err(|e| erreur("SetFocus", &e)),
                GesteUia::Invoquer => {
                    motif_exige::<IUIAutomationInvokePattern>(element, UIA_InvokePatternId)?
                        .Invoke()
                        .map_err(|e| erreur("Invoke", &e))
                }
                GesteUia::Basculer => {
                    motif_exige::<IUIAutomationTogglePattern>(element, UIA_TogglePatternId)?
                        .Toggle()
                        .map_err(|e| erreur("Toggle", &e))
                }
                GesteUia::Choisir => motif_exige::<IUIAutomationSelectionItemPattern>(
                    element,
                    UIA_SelectionItemPatternId,
                )?
                .Select()
                .map_err(|e| erreur("Select", &e)),
                GesteUia::Defiler(a) => {
                    motif_exige::<IUIAutomationScrollPattern>(element, UIA_ScrollPatternId)?
                        .SetScrollPercent(UIA_ScrollPatternNoScroll, f64::from(a))
                        .map_err(|e| erreur("SetScrollPercent", &e))
                }
            }
        }
    }

    /// L'élément gardé d'indice `i` ; un indice hors de la dernière lecture rend `E_INVALIDARG`,
    /// « <appel> : indice hors de l'arbre », `appel` étant la méthode du trait `Bureau` qui le
    /// demande, comme pour `non_ouverte` : aucun appel de Windows n'est parti.
    fn element(&self, i: usize, appel: &str) -> Result<&IUIAutomationElement, ErreurUia> {
        self.elements.get(i).ok_or_else(|| ErreurUia {
            code: INDICE_HORS_DE_L_ARBRE,
            texte: format!("{appel} : indice hors de l'arbre"),
        })
    }
}

/// Les enfants en cache de `element`, dans leur ordre ; aucun, que `GetCachedChildren` rend en
/// erreur de code `HRESULT(0)`, donne une liste vide.
fn enfants(element: &IUIAutomationElement) -> Result<Vec<IUIAutomationElement>, ErreurUia> {
    // SAFETY: `element` et la liste rendue sont des interfaces vivantes de ce fil ; chaque indice
    // demandé est sous la longueur que la liste vient de dire.
    unsafe {
        let Some(liste) = present("GetCachedChildren", element.GetCachedChildren())? else {
            return Ok(Vec::new());
        };
        let nombre = liste.Length().map_err(|e| erreur("Length", &e))?;
        (0..nombre)
            .map(|i| liste.GetElement(i).map_err(|e| erreur("GetElement", &e)))
            .collect()
    }
}

/// L'élément `element`, lu dans le cache, avec l'indice de son parent. Chaque champ se pose d'une
/// lecture : l'état d'un motif par l'accesseur `Cached…` du motif, `Some` si et seulement si
/// l'élément l'offre, jamais par une propriété de l'élément, qui rendrait une valeur par défaut
/// sans le motif ; `annonce` par `IUIAutomationElement2` ; `fenetre` vrai pour un HWND natif non
/// nul ; `hors` toujours faux, que seul le domaine pose. Toute lecture ratée fait échouer la
/// lecture de l'arbre : `CachedIsPassword`, `CachedProcessId` et `CachedNativeWindowHandle` n'ont
/// aucune valeur par défaut.
fn lire_l_element(
    element: &IUIAutomationElement,
    parent: Option<usize>,
) -> Result<ElementLu, ErreurUia> {
    // SAFETY: `element` et ses motifs sont des interfaces vivantes de ce fil ; chaque accesseur ne
    // lit que le cache, et la crate reçoit puis libère les chaînes rendues.
    unsafe {
        let genre = element
            .CachedControlType()
            .map_err(|e| erreur("CachedControlType", &e))?;
        let nom = element.CachedName().map_err(|e| erreur("CachedName", &e))?;
        let id = element
            .CachedAutomationId()
            .map_err(|e| erreur("CachedAutomationId", &e))?;
        let classe = element
            .CachedClassName()
            .map_err(|e| erreur("CachedClassName", &e))?;
        let raccourci = element
            .CachedAcceleratorKey()
            .map_err(|e| erreur("CachedAcceleratorKey", &e))?;
        let acces = element
            .CachedAccessKey()
            .map_err(|e| erreur("CachedAccessKey", &e))?;
        let annonce = element
            .cast::<IUIAutomationElement2>()
            .map_err(|e| erreur("IUIAutomationElement2", &e))?
            .CachedLiveSetting()
            .map_err(|e| erreur("CachedLiveSetting", &e))?;
        let motdepasse = element
            .CachedIsPassword()
            .map_err(|e| erreur("CachedIsPassword", &e))?;
        let actif = element
            .CachedIsEnabled()
            .map_err(|e| erreur("CachedIsEnabled", &e))?;
        let pid = element
            .CachedProcessId()
            .map_err(|e| erreur("CachedProcessId", &e))?;
        let fenetre = element
            .CachedNativeWindowHandle()
            .map_err(|e| erreur("CachedNativeWindowHandle", &e))?;
        let coche = motif::<IUIAutomationTogglePattern>(element, UIA_TogglePatternId)?
            .map(|m| m.CachedToggleState())
            .transpose()
            .map_err(|e| erreur("CachedToggleState", &e))?;
        let deplie =
            motif::<IUIAutomationExpandCollapsePattern>(element, UIA_ExpandCollapsePatternId)?
                .map(|m| m.CachedExpandCollapseState())
                .transpose()
                .map_err(|e| erreur("CachedExpandCollapseState", &e))?;
        let choisi =
            motif::<IUIAutomationSelectionItemPattern>(element, UIA_SelectionItemPatternId)?
                .map(|m| m.CachedIsSelected())
                .transpose()
                .map_err(|e| erreur("CachedIsSelected", &e))?;
        let lecture_seule = motif::<IUIAutomationValuePattern>(element, UIA_ValuePatternId)?
            .map(|m| m.CachedIsReadOnly())
            .transpose()
            .map_err(|e| erreur("CachedIsReadOnly", &e))?;
        let defile = match motif::<IUIAutomationScrollPattern>(element, UIA_ScrollPatternId)? {
            Some(m) => Some(Defile {
                vertical: m
                    .CachedVerticallyScrollable()
                    .map_err(|e| erreur("CachedVerticallyScrollable", &e))?
                    .as_bool(),
                horizontal: m
                    .CachedHorizontallyScrollable()
                    .map_err(|e| erreur("CachedHorizontallyScrollable", &e))?
                    .as_bool(),
            }),
            None => None,
        };
        let invocable =
            motif::<IUIAutomationInvokePattern>(element, UIA_InvokePatternId)?.is_some();
        Ok(ElementLu {
            parent,
            genre: genre.0,
            nom: texte(&nom),
            id: texte(&id),
            classe: texte(&classe),
            raccourci: texte(&raccourci),
            acces: texte(&acces),
            annonce: annonce.0,
            motdepasse: motdepasse.as_bool(),
            actif: actif.as_bool(),
            pid: pid as u32,
            fenetre: !fenetre.is_invalid(),
            hors: false,
            coche: coche.map(|etat| etat.0),
            deplie: deplie.map(|etat| etat.0),
            choisi: choisi.map(|choisi| choisi.as_bool()),
            lecture_seule: lecture_seule.map(|seule| seule.as_bool()),
            defile,
            invocable,
        })
    }
}
