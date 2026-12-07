# ADR-0006 — L'interface : une ligne par résultat, des codes de sortie fixes, précisés

- **Statut** : accepté le 2026-11-21
- **Contexte amont** : [ADR-0004](0004-interface-sortie-codes-et-selecteur.md), qu'il remplace ; le plan maître du lot 1, `.claude/plans/lot1-l-outil-et-l-essai-de-pupitre.md`, décisions 7, 8, 11 et 12, et ce que la décision 5 dit des candidates ; le plan de sa tranche 1, `.claude/plans/lot1-tranche1-le-socle-le-clavier-et-l-application-d-essai.md`, décisions 4, 6 et 7, et, pour la frappe par la disposition du clavier, 2 et 9
- **Amendé** le 2026-11-28 : tranche 2 du lot 1 — un changement amende cet ADR en place ; une valeur entre guillemets dès qu'elle porte un caractère blanc d'Unicode resté tel quel après l'échappement ; le sélecteur : des candidats sans W ni éléments écartés, des textes comparés après NFC et les espaces insécables, `--type` sans égard à la casse, le type inconnu et le sélecteur vide en 64, `--rang` à partir de 1, `--contient` et `--dans` non vides ; `--x` et `--y` négatifs, en pixels physiques depuis la zone cliente, et `--crans` positif vers le haut
- **Amendé** le 2026-12-05 : tranche 2 du lot 1 — avec `--comme-au-clavier`, Verr. Maj illisible refusée en 1 ; les sorties des lectures, la ligne d'un élément et ses clés dans leur ordre ; l'échéance unique de l'attente et le document de la page ; les codes et les messages des lectures ; « pas encore livrée » réservé aux sous-commandes de la tranche 3 ; la ligne `[Capture]` et ses clés, les codes et les messages de la capture ; les quatre messages de la règle du champ de KeePassXC à la place de son refus entier, et son focus illisible au 1
- **Amendé** le 2026-12-06 : tranche 2 du lot 1 — l'algorithme de `choisir`, `defiler` vertical et le délai dépassé pendant le geste ; les codes et les messages des gestes de l'automatisation ; les codes et les messages de `clic` et de `molette` : le point hors de la zone cliente, hors de l'écran ou recouvert au 1, la zone cliente illisible et `pilote` non sensible au DPI au 3 ; les essais de bout en bout de la lecture et de la capture nommés dans « Confirmation »
- **Amendé** le 2026-12-07 : tranche 2 du lot 1 — les essais de bout en bout des gestes de l'automatisation et du pointeur nommés dans « Confirmation »

## Contexte

Une session lit ce que rend `pilote`, enchaîne ses appels selon leurs codes de sortie, et désigne
les éléments d'une fenêtre par un sélecteur. Elle l'appelle depuis PowerShell 5.1 comme depuis Git
Bash. Un format flou, un code qui change de sens ou un sélecteur qui choisit au hasard ferait agir
la session sur le mauvais élément.

ADR-0004 a fixé une ligne par résultat, des codes qui ont chacun un sens et un sélecteur exact. Le
plan maître du lot 1 et le plan de sa tranche 1 ont dit ce qu'il laissait ouvert : le vocabulaire et
les échappements de la sortie, les codes précisés et chaque message mot pour mot, les candidates,
les bornes, l'attente, les options de `focus`, le sens de `--dans`, et la frappe par la disposition
du clavier. Comme un ADR ne se réécrit pas, celui-ci reprend tout ADR-0004 avec ces précisions,
qu'Edouard a acceptées avec ces plans, le 2026-11-21.

## Options

1. **Du JSON seulement.** Précis, mais lourd à lire pour une session dans un terminal, et le
   design le laisse optionnel.
2. **Du texte libre, comme le script de l'essai.** Lisible, mais sans forme stable.
3. **Les erreurs de `clap` telles qu'il les écrit.** Rien à traduire, mais elles sont en anglais,
   sur plusieurs lignes, et sortent en 2, le code d'« introuvable ».
4. **Une ligne de texte par résultat, d'une forme fixe, des codes de sortie qui ont chacun un sens,
   et des messages d'une ligne, en français, que les tests vérifient mot pour mot.**

## Décision

L'option 4.

### La sortie

- Une ligne par résultat, sur la sortie standard : le type entre crochets, le nom entre chevrons,
  puis des champs `clé=valeur`, par exemple `[Edit] <Chercher dans le texte des idées> id=recherche
  raccourci=/`.
- Le type d'un élément est celui de l'automatisation, sans « ControlType » (`Edit`, `Button`,
  `Group`, `RadioButton`, `Document`…) ; les autres lignes ont leur type : `Fenetre`, `Capture`,
  `Processus`, `Dossier`, `Annonce`, `Ecoute`.
- Les clés sont en ASCII, sans accent : `id`, `classe`, `valeur`, `raccourci` (la touche déclarée),
  `acces`, `annonce` (`polite` ou `assertive`), `etat` (une liste, séparée par des virgules, parmi
  `coche`, `decoche`, `indetermine`, `choisi`, `inactif`, `deplie`, `replie`, `lecture-seule`),
  `dans`, `rang`, `motdepasse=oui` (qui remplace la valeur), `processus`, `pid`,
  `premier-plan=oui`, `largeur`, `hauteur`, `zone-cliente`.
- `arbre` indente ses lignes dans l'ordre du document, et dit le réglage d'annonce d'un élément qui
  en porte un (`annonce=polite`). `focus` et `trouver` disent le groupe qui contient l'élément
  (`dans=<nom>`) : trois boutons « Toutes » de trois groupes s'y distinguent.
- La sortie est en UTF-8, sans BOM. Un refus ou une erreur d'usage se dit en une ligne, en français,
  sur la sortie d'erreur ; rien ne s'écrit alors sur la sortie standard.

**Les échappements.** Dans un nom, `\` s'écrit `\\`, un retour à la ligne `\n`, un retour chariot
`\r`, une tabulation `\t`, `>` s'écrit `\>`, et tout autre caractère de contrôle, U+2028 et U+2029
compris, `\u{XXXX}`, en chiffres hexadécimaux majuscules, quatre au moins. Une valeur porte les
mêmes échappements, et s'écrit entre guillemets si elle contient une espace — tout caractère blanc
d'Unicode resté tel quel après l'échappement, U+00A0, U+2007 et U+202F compris — ou un guillemet,
ses guillemets en `\"` ; une valeur vide s'écrit `""`, une valeur absente n'a pas sa clé. Chaque
message échappe de même les noms, les titres, les chemins et les caractères qu'il cite, chaque titre
entre chevrons. `--nom` et `--titre` reçoivent le texte brut, sans échappement.

**Les sorties de la tranche 1.**

- `fenetres` écrit une ligne par fenêtre, `[Fenetre] <titre> processus=<nom> pid=<pid>`, le nom
  sans `.exe` (`processus=""` s'il ne se lit pas), plus `premier-plan=oui` pour celle qui l'a. Il
  liste les candidates de tous les processus, sauf celles que la liste de refus refuse
  ([ADR-0005](0005-garde-fous-fenetre-retenue-et-premier-plan.md)), rangées par nom de processus
  sans égard à la casse (puis tel quel), puis par PID, puis par titre, octet par octet.
- `activer` écrit la ligne de la fenêtre retenue, qui porte `premier-plan=oui` si W elle-même a le
  premier plan.
- `touche` et `taper` n'écrivent rien sur la sortie standard.

**Les sorties des lectures.**

- La ligne d'un élément : `[<Type>] <nom>`, puis, dans cet ordre, `id`, `classe`, `valeur` ou
  `motdepasse=oui`, `raccourci`, `acces`, `annonce`, `etat`, `dans`, `rang`. Un nom vide n'a pas de
  chevrons ; un `id`, une `classe`, un `raccourci` ou un `acces` vides n'ont pas leur clé.
  `valeur` ne paraît que pour un élément qui offre le motif Value, `valeur=""` s'il est vide ;
  `motdepasse=oui` la remplace pour un élément marqué en cache, marqué au moment de lire sa valeur,
  ou, pour `focus`, marqué dans le focus lu
  ([ADR-0005](0005-garde-fous-fenetre-retenue-et-premier-plan.md), « Les valeurs secrètes ne
  sortent jamais »). `annonce` vaut `polite` ou `assertive`, absente sinon ; `etat` suit l'ordre de
  la liste des clés, `coche`, `decoche` ou `indetermine`, puis `choisi`, `inactif`, `deplie` ou
  `replie`, `lecture-seule`, absent s'il n'y en a aucun.
- `focus`, `trouver`, `valeur` et `defilables` portent `dans` ; `trouver` porte aussi `rang`, le
  rang de l'élément parmi les candidats ; `arbre` ne porte ni l'un ni l'autre.
- `arbre` commence par la ligne de W, puis écrit chaque élément non écarté, en ordre de document,
  indenté de deux espaces par niveau. `--max` compte ses lignes : un arbre coupé sort en 0, avec
  « arbre coupé : <max> lignes sur <n> » sur la sortie d'erreur, et rien ne se lit des lignes
  coupées. `arbre --dans <nom>` montre les sous-arbres les plus extérieurs dont la racine porte ce
  nom (hors W, `Window` et `Document`, comme `--dans` du sélecteur), chacun indenté depuis sa
  racine ; aucun sort en 2.
- `trouver` écrit une ligne par candidat, ou la seule du rang de `--rang` ; `focus` et `valeur`, la
  seule ligne de leur élément ; `defilables`, une ligne par élément non écarté qui défile dans un
  sens au moins, W exclue, comme des candidats du sélecteur. Un élément qui ne défile
  qu'horizontalement y paraît, alors que `defiler` n'agit qu'à la verticale et le refuse en 3
  (« Les gestes de l'automatisation »).

**La sortie de la capture.** `capture` écrit une seule ligne, `[Capture] <chemin> largeur=<l>
hauteur=<h> zone-cliente=<x>,<y>,<l>,<h>` : le chemin que nomme `--sortie`, échappé comme un nom ;
la taille de l'image rognée, en pixels physiques ; la zone cliente, relative au coin haut gauche de
l'image rognée, sans la clé si elle ne se lit pas
([ADR-0005](0005-garde-fous-fenetre-retenue-et-premier-plan.md), « Les captures »).

### Les codes de sortie

| Code | Sens |
|---|---|
| 0 | fait |
| 1 | refus : fenêtre refusée, à la retenue comme après l'activation ; fenêtre pas au premier plan, ou que Windows refuse d'y mettre ; le premier plan changé avant un appel de l'automatisation qui agit ; pendant la frappe, un envoi que Windows n'insère pas du tout quand le premier plan a changé ; poste verrouillé ; touche interdite ; fenêtre plus élevée, ou niveau d'intégrité illisible ; touche de modification enfoncée ; journal inaccessible ; focus hors de la fenêtre visée ; pour `clic` et `molette`, le point hors de la zone cliente, hors de l'écran ou recouvert par une autre fenêtre ; les refus de KeePassXC pour `taper` et `touche`, son focus illisible compris ; `valeur` sur un champ de mot de passe ; fenêtre réduite ou de KeePassXC pour une capture ; exécutable refusé pour `lancer` ; dossier encore utilisé, ou dont le chemin n'est plus `%TEMP%\pl-<n>`, pour `nettoyer` ; un autre geste en cours après 5 s d'attente ; par la disposition du clavier, un caractère absent du clavier ou une touche morte ; avec `--comme-au-clavier`, Verr. Maj allumée ou illisible |
| 2 | introuvable : fenêtre ou élément, ou plusieurs candidats sans `--titre`, `--pid` ou `--rang`, ou aucun au rang ; la fenêtre retenue disparue après l'activation ; l'élément focalisé qui ne répond pas au sélecteur de `focus` ; aucun élément pour `arbre --dans` ; la valeur qui diffère de `--egale`, avec ou sans `--attendre` ; l'élément disparu ; avec `--attendre`, rien de trouvé dans le délai |
| 3 | le geste a échoué : l'élément n'offre pas le geste demandé (le motif Invoke pour `invoquer`, Scroll pour `defiler`, Value pour `valeur`, ni Toggle ni SelectionItem pour `choisir`), l'élément inactif ou qui refuse le geste, l'état de `choisir` qui ne change pas en 2 s, l'élément qui n'est pas coché après deux bascules, l'élément qui ne défile pas verticalement, un délai de l'automatisation dépassé pendant le geste, qui a pu agir, la fenêtre qui ne répond pas, une capture vide ou toute noire, `pilote` qui n'est pas sensible au DPI pour une capture, un clic ou une molette, la zone cliente illisible pour un clic ou une molette, un envoi de la frappe que Windows n'insère qu'en partie, ou pas du tout quand le premier plan est encore accepté, ou un envoi de l'activation qu'il n'insère qu'en partie, ou un envoi du pointeur qu'il n'insère qu'en partie ou pas du tout, quel que soit le premier plan, chaque insertion partielle après le relâchement tenté, une erreur du système que rien ne prévoit, un délai de l'automatisation dépassé, une ligne du journal perdue après un geste, une panique rattrapée ; le message, « échec du système : … », dit lequel |
| 64 | usage : une option inconnue, manquante ou mal formée, une valeur hors de ses bornes, une touche inconnue, un texte illisible, vide, trop long ou qui porte un caractère de contrôle, un fichier ou une entrée standard illisibles, un type inconnu, un sélecteur vide, `--rang` pour `focus`, un fichier non écrit pour `capture`, une sous-commande pas encore livrée |

Une erreur d'usage que l'analyse des arguments rendrait en 2 sort en 64. Chaque refus dit sa raison,
et chaque essai d'un refus vérifie ce message, pas seulement le code.

### Les messages

Les messages que les tests vérifient, mot pour mot :

| Code | Message |
|---|---|
| 1 | `fenêtre refusée : processus <nom>` |
| 2 | `aucune fenêtre de « <nom> »` |
| 2 | `plusieurs fenêtres de « <nom> » : <titre> <titre> ; --titre ou --pid départage` |
| 1 | `un autre geste est en cours depuis 5 s` |
| 1 | `poste verrouillé` |
| 1 | `fenêtre plus élevée que pilote` |
| 1 | `niveau d'intégrité illisible` |
| 1 | `touche de modification enfoncée` |
| 1 | `Windows a refusé le premier plan` |
| 1 | `le premier plan a changé : <k> unités sur <n> sont parties` |
| 1 | `point hors de la zone cliente : <x>,<y> pour <l>×<h>` |
| 1 | `point hors de l'écran : <x>,<y>` |
| 1 | `point recouvert par une autre fenêtre` |
| 3 | `échec du système : zone cliente illisible` |
| 1 | `touche interdite : <touche>` |
| 64 | `touche inconnue : <touche>` |
| 1 | `caractère absent du clavier : « <c> »` |
| 1 | `touche morte : « <c> »` |
| 1 | `Verr. Maj est allumée` |
| 1 | `Verr. Maj illisible` |
| 1 | `KeePassXC : un texte qui porte une tabulation ou un saut de ligne est refusé` |
| 1 | `KeePassXC : focus dans un champ de mot de passe ; <k> unités sur <n> sont parties` |
| 1 | `KeePassXC : seules les touches de déplacement passent dans un champ de mot de passe ; <k> unités sur <n> sont parties` |
| 1 | `KeePassXC : focus illisible ; <k> unités sur <n> sont parties` |
| 1 | `journal inaccessible : ouvert dans une autre application ?` |
| 64 | `type inconnu : <type>` |
| 64 | `sélecteur vide : --nom, --contient, --type, --id, --classe ou --dans` |
| 1 | `focus hors de la fenêtre visée` |
| 1 | `valeur non rendue : champ de mot de passe` |
| 2 | `aucun élément ne répond au sélecteur` |
| 2 | `plusieurs éléments répondent au sélecteur : <n> ; --rang départage` |
| 2 | `aucun élément au rang <r> : <n> candidats` |
| 2 | `l'élément focalisé ne répond pas au sélecteur` |
| 2 | `aucun élément « <nom> » pour --dans` |
| 2 | `la valeur diffère de « <texte> »` |
| 2 | `l'élément a disparu` |
| 3 | `échec du système : la fenêtre ne répond pas` |
| 3 | `échec du système : délai de l'automatisation dépassé` |
| 3 | `échec du système : l'élément est inactif` |
| 3 | `échec du système : l'élément refuse le geste` |
| 3 | `échec du système : l'élément n'offre pas le motif Value` |
| 3 | `échec du système : l'élément n'offre pas le motif Invoke` |
| 3 | `échec du système : l'élément n'offre pas le motif Scroll` |
| 3 | `échec du système : l'élément n'offre ni Toggle ni SelectionItem` |
| 3 | `échec du système : l'état n'a pas changé en 2 s` |
| 3 | `échec du système : l'élément n'est pas coché après deux bascules` |
| 3 | `échec du système : l'élément ne défile pas verticalement` |
| 3 | `échec du système : délai de l'automatisation dépassé pendant le geste ; il a pu agir : relire avant de rejouer` |
| 1 | `capture refusée : fenêtre de KeePassXC` |
| 1 | `capture refusée : fenêtre réduite` |
| 3 | `échec du système : pilote n'est pas sensible au DPI` |
| 3 | `échec du système : capture vide` |
| 3 | `échec du système : capture toute noire` |
| 64 | `fichier non écrit : <chemin>` |
| 0 | `arbre coupé : <max> lignes sur <n>` (sur la sortie d'erreur) |
| 64 | `pas encore livrée : <sous-commande>` |
| 64 | `texte illisible : ni UTF-8 ni UTF-16 à BOM` |
| 64 | `texte trop long : <n> caractères, 10000 au plus` |
| 64 | `texte trop long : plus de 40006 octets, 10000 caractères au plus` |
| 64 | `caractère de contrôle : U+<XXXX>` |
| 64 | `texte vide` |
| 64 | `fichier illisible : <chemin>` |
| 64 | `entrée standard illisible` |
| 64 | `option inconnue : <arg>` |
| 64 | `option requise : <arg>` |
| 64 | `valeur manquante : <arg>` |
| 64 | `valeur refusée : <arg>` |
| 64 | `options incompatibles : <arg>` |
| 64 | `trop de valeurs : <arg>` |
| 64 | `sous-commande inconnue : <arg>` |
| 64 | `sous-commande manquante` |
| 64 | `usage : <première ligne de clap>` |
| 3 | `échec du système : <ce qui a échoué>` |

- Chaque message part sur la sortie d'erreur, en une ligne ; ses noms, ses titres, ses chemins et
  ses caractères y sont échappés, `<c>` étant le caractère échappé.
- Les titres de « plusieurs fenêtres » s'écrivent chacun entre chevrons, rangés comme les lignes de
  `fenetres`.
- `<arg>` est le nom que `clap` donne à l'argument (`--fenetre <FENETRE>`), tel quel ; le texte tapé
  (une option ou une sous-commande inconnues) s'y échappe.
- `<XXXX>` est le point de code du caractère de contrôle, en chiffres hexadécimaux majuscules,
  quatre au moins : `U+001B`, `U+0085`.
- Un échec du système nomme ce qui a échoué : par exemple « échec du système : SendInput a inséré
  <k> événements sur <n> ; relâchement : <m> sur <p> », après le relâchement tenté d'un envoi inséré
  en partie (ADR-0005, « Les lots »), ou sans sa seconde moitié quand le début inséré n'avait rien
  laissé enfoncé ; « échec du système : le journal n'a pas reçu sa ligne » ; « échec du système :
  panique ».

### L'analyse

- Toutes les sous-commandes du lot s'analysent, bornes comprises, sans lire aucune fenêtre :
  `clap`, puis, pour `touche`, les touches interdites, jugées sur tous les arguments (1), puis les
  inconnues (64) ; pour `taper`, le texte lu, décodé, admis et borné quelle que soit sa source (64).
  Une touche inconnue placée avant une interdite ne la cache pas : l'ordre des arguments ne change
  ni le code ni le message.
- L'aide (`--help`) et la version (`--version`, « pilote <version> (<commit>) », le commit en 12
  chiffres hexadécimaux, ou « inconnu ») s'écrivent sur la sortie standard, en 0. `pilote` seul sort
  en 64, « sous-commande manquante ».
- Une sous-commande que `clap` accepte et que la version ne livre pas encore est une commande
  valide : elle exige le journal, comme toute commande valide (1 sinon), puis sort en 64, « pas
  encore livrée : <sous-commande> », avec sa ligne au journal. Au terme de la tranche 2, cela ne
  vaudra plus que pour les sous-commandes de la tranche 3, `taille`, `lancer`, `fermer`, `nettoyer`
  et `annonces` ; les lectures `focus`, `arbre`, `trouver`, `valeur` et `defilables` sont livrées, et
  `capture` aussi.
- Pour `focus` et `trouver`, le sélecteur se juge à l'analyse (le type inconnu, en 64), et `focus`
  refuse `--rang` d'abord (64) ; pour `valeur`, `focaliser`, `invoquer`, `choisir` et `defiler`,
  le sélecteur vide sort aussi en 64 (« Le sélecteur »).

### Le journal, vu de la session

Le journal et sa ligne sont ceux d'ADR-0005. Ce qu'une session en voit : une commande valide qui ne
peut pas ouvrir le journal sort en 1, « journal inaccessible : ouvert dans une autre application ? »,
avant toute lecture de fenêtre et tout geste ; l'aide, la version et un refus de l'analyse (l'usage,
une touche interdite, un texte illisible, vide ou trop long) gardent leur code, que le journal s'ouvre ou non ; après
un geste, une ligne qui ne parvient pas au journal fait sortir en 3, « échec du système : le journal
n'a pas reçu sa ligne ».

### La fenêtre

- Chaque sous-commande qui touche une fenêtre la nomme par `--fenetre <processus>`, le nom du
  processus sans `.exe`, comparé sans égard à la casse ni au suffixe ; il refuse un caractère de
  contrôle et plus de 260 caractères (64). `--titre <texte>` départage les fenêtres d'un même
  processus par égalité exacte, et vise un dialogue précis ; `--pid <nombre>` départage deux
  processus de même nom, comme deux établis titrés « pupitre ».
- **Les candidates** sont les fenêtres de premier niveau, visibles, non masquées par DWM, ni
  fenêtres d'outil (`WS_EX_TOOLWINDOW`) ni sans titre, qui appartiennent au processus nommé par
  `--fenetre` ou à l'un de ses descendants. Une liste ouverte ou une bulle de WebView2, sans titre,
  n'en est donc pas. Une fenêtre réduite ou possédée en est une : `capture` refuse une fenêtre
  réduite (1), `activer` la restaure. Une fenêtre masquée n'en est pas (2).
- Les candidates que la liste de refus refuse s'écartent avant le compte, et ne sont jamais citées ;
  s'il n'en restait que de refusées, l'outil refuse (1). Il en faut alors exactement une, ou
  `--titre` ou `--pid` pour en garder une. La fenêtre retenue et le premier plan accepté sont ceux
  d'ADR-0005.

### Le sélecteur

- Les candidats sont tous les éléments de l'arbre lu, sauf la fenêtre retenue W elle-même et les
  éléments écartés ([ADR-0005](0005-garde-fous-fenetre-retenue-et-premier-plan.md), « Ce qu'on lit
  reste dans la fenêtre retenue »), en ordre de document ; les options se cumulent.
- `--nom` compare en égalité exacte, `--contient` en sous-chaîne. `--nom`, `--contient`, `--dans`
  et `--egale` comparent après la normalisation NFC, U+00A0, U+202F et U+2007 comptés pour des
  espaces, des deux côtés, sensibles à la casse. `--id` compare l'identifiant d'automatisation et
  `--classe` la classe, en égalité exacte, sans normalisation.
- `--type` prend un nom de la table des 41 types de l'automatisation (`Button` … `AppBar`, 50000 à
  50040), sans égard à la casse ASCII ; un nom inconnu sort en 64 à l'analyse, « type inconnu :
  <type> », le type échappé.
- `--dans <nom>` garde les éléments dont un ancêtre porte ce nom, à toute profondeur ; ni W, ni un
  ancêtre de type `Window` ou `Document` ne comptent : deux groupes emboîtés de même nom comptent
  tous deux, et les éléments d'un dialogue que W possède ne se désignent pas par le nom du
  dialogue. Le champ `dans=` nomme le plus proche ancêtre nommé de type `Group`, ou, à défaut, le
  plus proche ancêtre nommé hors la fenêtre et le document.
- `--contient` et `--dans`, celui du sélecteur comme celui d'`arbre`, refusent un texte vide, en 64
  à l'analyse (« valeur refusée : --contient <CONTIENT> », « valeur refusée : --dans <DANS> ») :
  vide, `--contient` ne filtrerait rien et `--dans` retiendrait tout ce qui est sous un ancêtre sans
  nom, que le champ `dans=` ne nomme jamais, quand chacun compte pour un sélecteur non vide ;
  `--nom`, `--id` et `--classe` admettent le texte vide, qui désigne un élément sans nom, sans
  identifiant ou sans classe.
- `--rang` compte à partir de 1, jusqu'à `u32::MAX` : `clap` refuse 0 (64, « valeur refusée :
  --rang <RANG> »).
- Un seul élément doit répondre : aucun sort en 2, « aucun élément ne répond au sélecteur » ;
  plusieurs sans `--rang`, en 2 avec leur nombre, « plusieurs éléments répondent au sélecteur :
  <n> ; --rang départage » ; un rang au-delà des candidats, en 2, « aucun élément au rang <r> :
  <n> candidats ».
- `focaliser`, `invoquer`, `choisir`, `defiler` et `valeur` exigent au moins une option parmi
  `--nom`, `--contient`, `--type`, `--id`, `--classe` et `--dans` (64, « sélecteur vide : --nom,
  --contient, --type, --id, --classe ou --dans ») : `--rang` seul ne désigne rien. `trouver` sans
  option rend tous les candidats, chacun avec son rang ; `focus` filtre l'élément focalisé, et
  refuse `--rang` (64, « options incompatibles : --rang <RANG> »).

Le choix d'un élément se fait dans le domaine pur, sur l'arbre que la couche Windows a lu
([ADR-0003](0003-domaine-pur-et-couche-windows.md)).

### L'attente

`--attendre <ms>`, sur `focus`, `trouver`, `valeur` et `arbre`, rejoue toutes les 100 ms ce qui
peut encore changer, jusqu'à l'échéance que dit la suite : une session ne peut pas dormir entre
deux appels.

- `trouver` et `valeur` attendent l'élément de leur sélecteur, `valeur --egale <texte>` sa valeur.
- `focus` accepte les options du sélecteur, et attend que l'élément focalisé y réponde, ou, sans
  elles, que le premier plan soit accepté et le focus dans la fenêtre au premier plan accepté, W
  ou un dialogue qu'elle possède.
- `arbre` attend le groupe de `--dans`, ou un document non vide.
- **Le document vide.** Un arbre est vide si le `Document` de la page, le premier en ordre de
  document qui n'a aucun ancêtre `Document` ni d'ancêtre `Window` autre que W (un dialogue que W
  possède passe avant la page), n'a aucun enfant, ou si aucun de ses éléments n'est d'un type hors
  de `Window`, `Pane` et `TitleBar`, le sous-arbre d'une `TitleBar` ne comptant pas ; un élément
  écarté n'y compte jamais. Un `Document` vide sous celui de la page (un `iframe` vide) ne rend pas
  l'arbre vide.
- **Une seule échéance** borne la commande : `max(2 000 ms, --attendre)`, comptée depuis sa
  première lecture de l'arbre, et, pour `focus`, dont le premier essai peut refuser le premier plan
  avant toute lecture, depuis ce premier essai. Une seule fonction du domaine relit l'arbre toutes
  les 100 ms tant qu'il est vide et que l'échéance n'est pas passée, puis rend ce qu'elle a lu,
  vide ou non, même sans `--attendre`.
- **Les reprises.** `--attendre` rejoue ensuite, toutes les 100 ms, tant que `--attendre` ne s'est
  pas écoulé depuis la même première lecture, les seuls jugements qui peuvent changer : aucun
  élément, aucun élément au rang, l'élément focalisé qui ne répond pas, le focus hors de la
  fenêtre visée, la valeur qui diffère, le groupe de `arbre --dans` absent. Chaque reprise relit
  l'arbre par la même fonction, bornée à la même échéance, et la dernière attente s'arrête à
  l'échéance : la commande ne dure jamais plus qu'elle, au temps d'une lecture près. L'ambiguïté,
  le mot de passe, le motif absent et l'élément disparu arrêtent tout de suite. À la borne, l'arrêt
  est le dernier jugement.

### Les gestes de l'automatisation

`focaliser` donne le focus à l'élément (`SetFocus`), quel que soit son type. `invoquer` n'emploie
que le motif Invoke. `defiler --a <n>` place le défilement vertical à `n` pour cent, sans toucher
à l'horizontal (`SetScrollPercent`, l'horizontal à `UIA_ScrollPatternNoScroll`) ; un élément qui
ne défile qu'à l'horizontale sort en 3, « l'élément ne défile pas verticalement ». Aucun geste
n'écrit sur la sortie standard : il sort en 0, sans ligne.

`choisir`, sur l'état lu dans l'arbre :

- Toggle d'abord, s'il est offert : rien si l'élément est coché ; sinon une bascule, puis l'état
  relu tout de suite et toutes les 100 ms, 2 s au plus, jusqu'à ce qu'il change (sinon 3, « l'état
  n'a pas changé en 2 s ») ; coché, 0 ; sinon (indéterminé, ou décoché depuis l'indéterminé) une
  seconde bascule, la même sonde, puis 3 s'il n'est pas coché, « l'élément n'est pas coché après
  deux bascules ». `choisir` ne décoche jamais.
- Sinon SelectionItem : rien si l'élément est choisi ; sinon `Select`, puis la même sonde.
- Sinon 3, « l'élément n'offre ni Toggle ni SelectionItem ».

Les sondes ne font que lire : un élément qui disparaît pendant elles sort aussitôt en 2, sans
attendre leur fin. Un délai de l'automatisation dépassé que rend l'appel qui agit, et non une
lecture, sort en 3, « échec du système : délai de l'automatisation dépassé pendant le geste ; il a
pu agir : relire avant de rejouer » : la session relit l'état avant de rejouer le geste.

`valeur` lit le motif Value et refuse un champ de mot de passe (1). Un élément qui n'offre pas le
motif fait sortir en 3. `arbre` montre tous les éléments de la vue de contrôle qui ne sont pas
écartés ; `--max` compte des lignes, et un arbre coupé le dit sur la sortie d'erreur.

### Les bornes

Au-delà, l'usage refuse (64) : `--attendre` jusqu'à 30 000 ms ; `--fois` de 1 à 100 ; `--max` à
400 par défaut, de 1 à 10 000 ; un texte à taper de 1 à 10 000 caractères, quelle que soit sa
source, et un fichier ou une entrée standard de 40 006 octets au plus ; `--crans` de -50 à 50,
sauf 0 ; `--pendant` de 1 à 300 s ; `--equivalent` de 100 à 400 ; `--a` de 0 à 100. `--crans`,
`--x` et `--y` admettent un nombre négatif à l'analyse, et les options de texte (`--texte`,
`--nom`, `--contient`, `--titre`, `--id`, `--classe`, `--dans`, `--egale`) une valeur qui commence
par un tiret. `--x` et `--y` sont des pixels physiques depuis le coin haut gauche de la zone
cliente ; un `--crans` positif tourne la molette vers le haut. Un point hors de la zone cliente
passe l'analyse, et le geste le refuse (1, « Les codes de sortie »).

Les 40 006 octets sont ceux du plus long texte admis : la BOM de l'UTF-16LE (2 octets), 10 000
caractères hors du plan de base (4 octets chacun) et le CRLF final que le décodage retire
(4 octets) ; l'UTF-8 n'en demande jamais plus (3, puis 4 par caractère, puis 2). `pilote` lit un
fichier ou l'entrée standard 40 007 octets au plus, et refuse le texte dès qu'ils dépassent 40 006,
sans lire la suite (« texte trop long : plus de 40006 octets, 10000 caractères au plus ») : un
fichier énorme ne se charge jamais en mémoire.

### Les touches et les textes à taper

- **Les textes** passent par `--texte`, par `--fichier`, qui lit l'UTF-8 avec ou sans BOM et
  l'UTF-16LE à BOM, ou par l'entrée standard (`-`). Un fichier ou l'entrée standard perd un seul
  saut de ligne final, celui qu'ajoutent le shell ou l'éditeur : CRLF, LF ou CR seul ; `--texte`
  part tel quel, et son saut final donne un Entrée. Un texte se compte en caractères, des
  valeurs scalaires d'Unicode. CRLF, CR seul et LF seul donnent chacun un Entrée, la tabulation un
  Tab, et tout autre caractère part tel quel, sans normalisation : une lettre décomposée reste deux
  caractères. Sans la disposition du clavier, chaque caractère part en unités UTF-16, les deux
  moitiés d'une paire de substitution dans le même envoi.
- **Un caractère de contrôle refuse**, quelle que soit la source, avant tout geste et après le
  retrait du saut final, sauf la tabulation, CR et LF : envoyé en Unicode, il arriverait à la
  fenêtre comme une commande, non comme du texte (0x08 efface, 0x16 colle, 0x03 interrompt un
  terminal). Le premier du texte décide : NUL sort en « texte illisible : ni UTF-8 ni UTF-16 à
  BOM », puisqu'il est la trace d'un UTF-16 sans BOM lu comme de l'UTF-8 ; tout autre en « caractère
  de contrôle : U+<XXXX> ». Un texte vide, après ce retrait, refuse aussi (« texte vide ») : il
  n'aurait rien à taper, et l'activation ne servirait à rien.
- **Les touches ont des noms**, qu'aucun shell ne réécrit, sans égard à la casse : `Tab`, `Echap`,
  `Entree`, `Espace`, `Retour`, `Suppr`, `Inser`, `Haut`, `Bas`, `Gauche`, `Droite`, `Debut`, `Fin`,
  `PageHaut`, `PageBas`, `F1` à `F12`, une lettre avec Ctrl ; `Ctrl`, `Maj` et `Alt` les précèdent,
  dans tout ordre, joints par `+`. `barre` pour `/` et `interrogation` pour `?`, seuls, se tapent par
  la disposition du clavier, comme `taper --comme-au-clavier`, et déclenchent ainsi le raccourci que
  la page écoute. `--fois` frappe la suite de touches autant de fois.
- **La frappe par la disposition** prend la disposition du fil focalisé : celui de la fenêtre
  focalisée (`GetGUIThreadInfo`), à défaut de l'active, puis de la fenêtre au premier plan, puis
  `GetKeyboardLayout` de ce fil ; dans une WebView2, ce fil est celui de `msedgewebview2`. `\n` et
  `\t` donnent Entrée et Tab, sans modificateur ; tout autre caractère prend la touche et l'état que
  rend `VkKeyScanExW`. Les états acceptés forment une liste fermée : 0 (la touche seule), 1 (Maj
  gauche), 6 (AltGr : Ctrl gauche puis Alt droite), 7 (Maj gauche, Ctrl gauche, Alt droite) ; puis la
  touche, puis les relâchements dans l'ordre inverse. Tout autre état refuse (« caractère absent du
  clavier ») : -1, Ctrl sans Alt, Alt sans Ctrl, l'un des bits 8, 16, 32, 64 ou 128 ; un caractère
  hors du plan de base aussi. Puis `ToUnicodeEx`, l'état du clavier intact, doit produire le seul
  caractère demandé ; une touche morte refuse (« touche morte »). Rien ne part que la disposition ne
  produise exactement.
- **Chaque événement de touche** porte la touche virtuelle et son code de balayage
  (`MapVirtualKeyExW`, `MAPVK_VK_TO_VSC_EX`) ; il est étendu quand l'octet haut du balayage vaut 0xE0,
  ou quand la touche est l'une de PageHaut, PageBas, Fin, Debut, Gauche, Haut, Droite, Bas, Inser et
  Suppr (0x21 à 0x28, 0x2D, 0x2E), dont `MapVirtualKeyExW` rend le code du pavé numérique, sans 0xE0.

### Ce qui précise ou change le plan de la tranche

Précisé pendant l'exécution de la tranche, les 21 et 22/11/2026.

- Un retour chariot seul à la fin d'un fichier ou de l'entrée standard est retiré, comme CRLF et
  LF : les trois formes donnent un Entrée, et un éditeur peut finir un fichier par l'une ou l'autre.
- Un texte qui porte un caractère de contrôle autre que la tabulation, CR et LF refuse en 64, et un
  texte vide de même : ni l'un ni l'autre n'a de texte à taper.
- Un fichier ou l'entrée standard se lisent 40 007 octets au plus, et plus de 40 006 refusent en 64
  sans lire la suite : la borne en caractères se tient sans charger un fichier énorme.
- Un envoi inséré en partie relâche au mieux ce que son début a enfoncé, et le message le dit
  (« relâchement : <m> sur <p> »).
- Pendant la frappe, un envoi que Windows n'insère pas du tout sort en 1, « le premier plan a
  changé », si le premier plan relu n'est plus accepté, et en 3 sinon.
- Les états acceptés par `--comme-au-clavier` forment la liste fermée {0, 1, 6, 7}, les bits 64 et
  128 refusés : Windows ne définit pas ces bits, et rien ne part que la disposition ne produise
  exactement.
- L'ordre des fenêtres compare le nom sans égard à la casse, puis le PID, puis le titre octet par
  octet, et range de même les titres du message « plusieurs fenêtres » : une même liste rend
  toujours le même ordre, dans la sortie comme dans le message.
- Une fenêtre W disparue après l'activation sort en 2, « aucune fenêtre » : la fenêtre visée n'est
  plus là, comme si la retenue ne l'avait pas trouvée.
- `activer` rejuge la liste de refus, mais ni KeePassXC ni les touches enfoncées : `activer` vers
  KeePassXC est permis, et rien ne se frappe après l'activation.
- La ligne d'`activer` ne porte pas `premier-plan=oui` quand un dialogue de W tient le premier
  plan : ce champ dit quelle fenêtre a le premier plan, et c'est alors le dialogue, accepté pour W.
- Une sous-commande que `clap` accepte mais que la tranche ne livre pas exige le journal (1 sinon),
  puis sort en 64 avec sa ligne : c'est une commande valide, et toute commande valide exige le
  journal avant de faire quoi que ce soit.
- Limite connue : une écriture ratée sur la sortie standard ne change pas le code de sortie, et un
  `fenetres` peut sortir en 0 sans sa ligne : l'issue est jugée avant d'être écrite.

### Ce que la tranche 2 précise ou change

Précisé par le plan de la tranche 2 du lot 1, qu'Edouard a accepté le 28/11/2026, et pendant son
exécution.

- Un changement amende cet ADR en place, selon `docs/modele/documentation.md`, et non plus par un
  nouvel ADR (« Conséquences »).
- Une valeur s'écrit entre guillemets dès que son texte échappé porte un caractère blanc d'Unicode,
  U+00A0, U+2007 et U+202F compris, et non plus la seule espace ASCII : la ligne d'un élément y fait
  passer des textes que l'application pilotée choisit (`id`, `classe`, `valeur`, `raccourci`,
  `acces`, `dans`), et `id=a<U+00A0>motdepasse=oui`, sans guillemets, se lirait comme une clé
  forgée. La tabulation, le retour et les autres caractères que l'échappement écrit (`\t`, `\n`,
  `\u{XXXX}`) ne changent pas de forme (« Les échappements »).
- Les candidats du sélecteur sont les éléments de l'arbre, sauf W et les éléments écartés ;
  `--nom`, `--contient`, `--dans` et `--egale` comparent après NFC, U+00A0, U+202F et U+2007
  comptés pour des espaces, des deux côtés ; `--type` prend un nom de la table des 41 types sans
  égard à la casse ASCII, et un nom inconnu sort en 64 ; `focaliser`, `invoquer`, `choisir`,
  `defiler` et `valeur` refusent le sélecteur vide, en 64 ; `--rang` va de 1 à `u32::MAX`, borné
  par `clap` ; `focus` refuse `--rang`, en 64 (« Le sélecteur »).
- `--contient` et `--dans`, celui du sélecteur comme celui d'`arbre`, refusent un texte vide, en
  64 à l'analyse : vide, chacun compterait pour un sélecteur non vide sans rien désigner, et
  `invoquer --contient "" --rang 1` agirait sur le premier élément de W ; `--nom`, `--id` et
  `--classe` gardent le texte vide, qui désigne un élément sans nom, sans identifiant ou sans classe
  (« Le sélecteur »).
- `--x` et `--y` admettent un nombre négatif à l'analyse, et sont des pixels physiques depuis le
  coin haut gauche de la zone cliente ; un `--crans` positif tourne vers le haut (« Les bornes »).
- Avec `--comme-au-clavier`, une Verr. Maj dont l'état ne se lit pas sort en 1, « Verr. Maj
  illisible » (« Les codes de sortie », « Les messages »).
- La ligne d'un élément a ses clés dans un ordre fixe ; `motdepasse=oui` remplace la valeur d'un
  élément marqué en cache, au moment de lire sa valeur ou dans le focus lu ; `arbre` commence par
  la ligne de W et indente de deux espaces par niveau ; `focus`, `trouver`, `valeur` et
  `defilables` portent `dans`, `trouver` seul `rang` ; un arbre coupé sort en 0 et le dit sur la
  sortie d'erreur ; `arbre --dans` montre les sous-arbres les plus extérieurs (« La sortie »).
- La sonde du document vide et les reprises de `--attendre` partagent une seule échéance,
  `max(2 s, --attendre)`, comptée depuis la première lecture, et non plus « au plus ce délai »
  chacune ; le document vide est celui de la page, le plus extérieur ; seuls les jugements qui
  peuvent changer se rejouent (« L'attente »).
- Les codes et les messages des lectures : au 1, le focus hors de la fenêtre visée et la valeur
  non rendue d'un mot de passe ; au 2, l'élément focalisé qui ne répond pas, aucun élément pour
  `arbre --dans`, la valeur qui diffère, avec ou sans `--attendre`, et l'élément disparu ; au 3, la
  fenêtre qui ne répond pas, le délai de l'automatisation, l'élément inactif ou qui refuse le
  geste, le motif Value absent ; au 64, le type inconnu, le sélecteur vide et `focus --rang` ; au 0,
  l'arbre coupé (« Les codes de sortie », « Les messages »). « valeur non rendue » ne se confond pas
  avec « valeur refusée : <arg> », le 64 de `clap`.
- `capture` écrit la ligne `[Capture]`, avec `largeur`, `hauteur` et `zone-cliente` (« La
  sortie ») ; au 1, la capture d'une fenêtre de KeePassXC ; au 3, la capture vide et `pilote` qui
  n'est pas sensible au DPI ; au 64, le fichier non écrit (« Les codes de sortie », « Les
  messages »).
- Le message du refus entier de KeePassXC se retire ; les quatre messages de la règle du champ
  entrent, et le focus illisible de KeePassXC entre au 1 (« Les codes de sortie », « Les
  messages »).
- « Pas encore livrée » ne vaudra plus, au terme de la tranche, que pour `taille`, `lancer`,
  `fermer`, `nettoyer` et `annonces` (« L'analyse »).
- L'algorithme de `choisir` se précise : l'état lu dans l'arbre décide de ne rien faire, la sonde
  le relit tout de suite puis toutes les 100 ms, et la seconde bascule ne part que d'un état
  changé sans être coché ; `defiler` ne place que le défilement vertical, et un élément qui ne
  défile qu'à l'horizontale sort en 3 ; un délai dépassé pendant l'appel qui agit sort en 3 en
  disant qu'il a pu agir (« Les gestes de l'automatisation »).
- Les codes et les messages des gestes de l'automatisation : au 1, le premier plan changé avant un
  appel qui agit, dans la forme des gestes du clavier, une unité y étant un appel qui agit ; au 3,
  le motif Invoke ou Scroll absent, ni Toggle ni SelectionItem, l'état inchangé en 2 s, l'élément
  pas coché après deux bascules, qui ne défile pas verticalement, et le délai dépassé pendant le
  geste (« Les codes de sortie », « Les messages »).
- Les codes et les messages de `clic` et de `molette` : au 1, le point hors de la zone cliente,
  hors de l'écran ou recouvert par une autre fenêtre, à la place du point hors de la fenêtre
  retenue ; au 3, la zone cliente illisible, `pilote` non sensible au DPI et un envoi du pointeur
  inséré en partie ou pas du tout ; le premier plan changé compte les clics ou les crans partis
  (« Les codes de sortie », « Les messages »).

## Conséquences

- La compétence décrit ce format, ces codes et ces messages ; un test du domaine garde chaque forme
  de ligne et chaque message.
- Une sous-commande pas encore livrée a déjà son usage, ses bornes et sa ligne au journal : la livrer
  ne change pas ce que la session écrit.
- **Difficile à changer** : tout ce que les sessions lisent, le format des lignes, le sens des codes
  et les messages. Un changement amende cet ADR en place (`docs/modele/documentation.md`), avec la
  compétence dans la même PR dès qu'elle existe.

## Confirmation

Les règles et les tests qui les tiennent, nommés par leur chemin :

- **Une valeur entre guillemets dès qu'elle porte un blanc ou un guillemet** (« Les
  échappements ») : `src/domaine/sortie.rs`, `valeur_entre_guillemets_si_blanc_d_unicode`,
  `valeur_entre_guillemets_si_espace_ou_guillemet`, `valeur_vide_s_ecrit_guillemets` et
  `valeur_echappe_ses_caracteres` : l'espace, U+00A0, U+2007, U+202F, U+3000 et le guillemet mettent
  la valeur entre guillemets, ces blancs gardés tels quels ; une tabulation, écrite `\t`, et un
  retour, écrit `\n`, n'en mettent pas ; vide, elle s'écrit `""`.
- **Les candidats et la comparaison des options du sélecteur** (« Le sélecteur ») :
  `src/domaine/selecteur.rs`, `candidats_excluent_la_racine_et_les_ecartes`,
  `nom_compte_les_insecables_pour_des_espaces`, `contient_et_dans_comparent_apres_normalisation`,
  `nom_est_sensible_a_la_casse_et_contient_une_sous_chaine`, `type_sans_egard_a_la_casse`,
  `id_et_classe_exacts` et `nom_et_id_en_egalite_et_non_en_sous_chaine` : ni W ni un élément écarté
  ne sont candidats ; U+00A0, U+202F et U+2007 valent une espace et une lettre décomposée sa forme
  NFC, du côté de l'élément comme de l'option, pour `--nom`, `--contient` et `--dans` ; la casse
  compte ; `--type` ne la compte pas ; `--id` et `--classe` comparent tels quels ; ni une partie
  stricte d'un nom ou d'un identifiant, ni un texte plus long, ne répondent à `--nom` ou à `--id`.
- **`--contient` et `--dans` non vides** (« Le sélecteur ») : `src/domaine/cli.rs`,
  `contient_et_dans_refusent_un_texte_vide` : `--contient ""` et `--dans ""`, du sélecteur comme
  d'`arbre`, sortent en 64, « valeur refusée : --contient <CONTIENT> » et « valeur refusée : --dans
  <DANS> » ; `--nom ""`, `--id ""` et `--classe ""` passent, avec leur texte vide.
- **`--dans` et les sous-arbres de `arbre --dans`** (« Le sélecteur ») : `src/domaine/selecteur.rs`,
  `dans_garde_tout_ancetre_hors_fenetre_et_document`, `sous_arbres_les_plus_exterieurs`,
  `sous_arbres_ignorent_les_ecartes`, `sous_arbres_freres_en_ordre_de_document`,
  `racine_volet_ne_compte_pas_pour_dans` et `dans_lu_sur_une_ligne_designe_l_element` : deux groupes
  emboîtés de même nom comptent tous deux ; ni W, ni un `Document`, ni un dialogue `Window` ne
  comptent, et le volet de W, témoin, compte ; la racine ne compte pas, même typée `Pane` ; une
  racine de sous-arbre est la plus extérieure, jamais un élément écarté, et deux groupes frères de
  même nom en sont deux, en ordre de document ; le champ `dans=` et `--dans` comptent les mêmes
  ancêtres, si bien qu'un candidat dont la ligne dit `dans=X` répond à `--dans X`. De bout en
  bout, sur une page de WebView2 : `tests/essais_lecture.rs`, `trois_toutes_departages_par_dans` et
  `groupes_emboites_de_meme_nom` : trois boutons radio de même nom portent chacun le `dans` de leur
  groupe et leur rang, `--dans` n'en garde qu'un, et un geste sans départage sort en 2 ; de deux
  groupes emboîtés de même nom, `--dans` garde les cases des deux, et `arbre --dans` ne montre
  qu'un sous-arbre, celui du plus extérieur, le second indenté sous lui.
- **Un seul élément, sinon 2** (« Le sélecteur ») : `src/domaine/selecteur.rs`,
  `choisir_un_refuse_l_ambiguite_et_le_rang_au_dela` et
  `rang_sans_candidat_dit_qu_aucun_element_ne_repond` : l'unique candidat sans `--rang`, le r-ième
  avec lui, et les trois messages du code 2, mot pour mot ; sans candidat, « aucun élément ne
  répond au sélecteur », avec `--rang` comme sans.
- **Le sélecteur vide et le type inconnu** (« Le sélecteur ») : `src/domaine/selecteur.rs`,
  `selecteur_vide_et_type_inconnu`, `type_inconnu_echappe` et
  `chaque_option_seule_rend_le_selecteur_non_vide` : 64 et leurs messages, le type tapé échappé ;
  `--rang` seul est un sélecteur vide, et chacune des six autres options, seule, ne l'est pas.
- **`--rang` à partir de 1** (« Le sélecteur ») : `src/domaine/cli.rs`, `rang_zero_sort_en_64` et
  `bornes_des_options` : 0 sort en 64, « valeur refusée : --rang <RANG> », 1 passe.
- **Les bornes, les nombres négatifs et les valeurs à tiret** (« Les bornes ») :
  `src/domaine/cli.rs`, `bornes_des_options`, `clic_accepte_un_point_negatif`,
  `molette_accepte_des_crans_negatifs`, `options_de_texte_admettent_un_tiret`,
  `taper_accepte_un_texte_qui_commence_par_un_tiret` et `aide_des_crans_dit_le_sens` : les bornes
  de chaque option ; `--x`, `--y` et `--crans` négatifs ; chaque option de texte du sélecteur, de
  `valeur`, d'`arbre`, de la cible et de `taper` porte une valeur à tiret ; l'aide de `molette` dit
  le sens des crans. De bout en bout : `tests/essais_gestes.rs`, `molette_defile_la_roulette` et
  `clic_hors_de_la_zone_cliente_sort_en_1` : des crans négatifs descendent la liste sous le point,
  des crans positifs la remontent ; un `--x` négatif passe l'analyse, et le geste le refuse.
- **Verr. Maj illisible** (« Les codes de sortie », « Les messages ») : `src/domaine/gestes.rs`,
  `verr_maj_illisible_refuse` : avec `--comme-au-clavier`, 1 et « Verr. Maj illisible », mot pour
  mot, sans aucun geste.
- **La ligne d'un élément** (« La sortie ») : `src/domaine/element.rs`,
  `ligne_d_element_dans_l_ordre_des_cles`, `valeur_suit_la_classe`, `motdepasse_remplace_la_valeur`,
  `nom_vide_sans_chevrons_et_annonce_assertive` et `etats_dans_l_ordre` : l'ordre des clés, la
  valeur pour le seul motif Value, `valeur=""`, `motdepasse=oui` à sa place, le nom vide sans
  chevrons, l'annonce et les états dans leur ordre.
- **Les sorties des lectures** (« La sortie ») : `src/domaine/lectures.rs`,
  `arbre_rend_les_lignes_indentees`, `arbre_coupe_le_dit_sur_la_sortie_d_erreur`,
  `arbre_dans_un_groupe`, `focus_rend_l_element_focalise`,
  `trouver_liste_les_candidats_avec_leur_rang`, `trouver_rang_rien_et_tout`,
  `valeur_rend_la_ligne_de_l_element`, `defilables_liste_ce_qui_defile` et
  `lecture_ecrit_sa_ligne_au_journal` : `arbre` commence par W et indente de deux espaces, sans
  `dans` ni `rang` ; coupé, il sort en 0 et le dit, sans rien lire des lignes coupées ; `--dans`
  montre les sous-arbres les plus extérieurs ; `focus`, `trouver`, `valeur` et `defilables` portent
  `dans`, `trouver` son rang ; chaque lecture a sa ligne au journal. De bout en bout :
  `tests/essais_lecture.rs`, `lecture_sonde_un_document_vide`,
  `lecture_rend_raccourci_annonce_et_etat`, `focus_rend_l_element_focalise` et
  `valeur_lit_le_champ` : `arbre` commence par la fenêtre et rend la page ; `raccourci`, `etat` et
  `annonce` passent d'une propriété lue par la couche Windows à leur clé ; `focus` et `valeur`
  rendent la valeur du champ, `valeur=""` s'il est vide. `tests/essais_gestes.rs`,
  `defilables_et_defiler` : `defilables` rend la ligne du cadre qui défile.
- **L'attente** (« L'attente ») : `src/domaine/lectures.rs`, `lecture_sonde_un_document_vide`,
  `document_vide_rend_ce_qu_il_a_apres_2_s`, `trouver_sur_un_document_vide_tient_sa_borne`,
  `trouver_attend_un_element_qui_arrive`, `focus_avec_selecteur_et_attente`,
  `ambiguite_ne_s_attend_pas`, `rejoue_et_arrete_selon_l_attente`, `attente_courte_rejoue_une_fois`
  et `valeur_egale` ; `src/domaine/element.rs`, `document_vide_regle` : le document vide se sonde
  toutes les 100 ms, 2 s au plus sans `--attendre` plus long, puis rend ce qu'il a lu ; l'échéance
  unique borne sonde et reprises, la dernière attente s'arrêtant à elle ; seuls les jugements qui
  peuvent changer se rejouent, l'ambiguïté, le mot de passe, le motif absent et l'élément disparu
  arrêtent tout de suite. De bout en bout : `tests/essais_lecture.rs`,
  `lecture_sonde_un_document_vide`, `trouver_attend_un_element_qui_arrive` et
  `valeur_lit_le_champ` : sitôt la page prête, la première lecture rend la fenêtre et la page,
  sans rien sur la sortie d'erreur ; `trouver --attendre` rend un bouton qui arrive une seconde
  après ; `valeur --egale` accepte la valeur tapée, et une autre valeur sort en 2. Sur le runner,
  le document n'est pas vide à la première lecture : la sonde n'y joue pas, et le domaine seul la
  tient. Cette première lecture rend souvent un arbre réduit, que la suivante complète, et
  qu'aucune règle n'attend encore (LE-3 du registre).
- **Les codes et les messages des lectures** (« Les codes de sortie », « Les messages ») :
  `src/domaine/lectures.rs`, `focus_hors_de_la_fenetre_visee_sort_en_1`,
  `valeur_refuse_un_mot_de_passe_meme_avec_egale`, `focus_avec_selecteur_et_attente`,
  `valeur_egale`, `valeur_illisible_fait_echouer_la_lecture`, `hote_qui_ne_repond_pas_sort_en_3`,
  `delai_et_erreur_de_l_automatisation`, `valeur_sans_motif_sort_en_3`, `arbre_mal_forme_sort_en_3`,
  `selecteur_vide_sort_en_64` et `focus_refuse_le_rang` ; `src/domaine/element.rs`,
  `arret_uia_classe_les_codes` : chaque message des lectures, mot pour mot, à son code. De bout en
  bout : `tests/essais_lecture.rs`, `focus_hors_de_la_fenetre_visee_sort_en_1`,
  `mot_de_passe_ne_sort_jamais`, `valeur_lit_le_champ`, `trouver_attend_un_element_qui_arrive` et
  `arbre_d_un_hote_fige_sort_en_3` : le focus hors de la fenêtre visée et la valeur non rendue au
  1, la valeur qui diffère et aucun élément au 2, la fenêtre qui ne répond pas au 3.
- **« Pas encore livrée »** (« L'analyse ») : `src/domaine/gestes.rs`,
  `sous_commande_pas_encore_livree_sort_en_64` et `pas_encore_livree_exige_le_journal`, sur
  `fermer` : 64, le journal exigé avant, et sa ligne.
- **La sortie, les codes et les messages de la capture** (« La sortie », « Les codes de sortie »,
  « Les messages ») : `src/domaine/capture.rs`, `capture_ecrit_le_png_et_dit_sa_ligne`,
  `keepassxc_par_explorer_refuse_la_capture`, `capture_refuse_une_fenetre_reduite`,
  `capture_sans_dpi_par_ecran_sort_en_3`, `capture_vide_sort_en_3`, `capture_vide_n_ecrit_rien`,
  `capture_noire_sort_en_3` et `capture_dans_un_dossier_absent_sort_en_64` : la ligne `[Capture]`,
  son chemin échappé, ses clés dans leur ordre, sans `zone-cliente` quand elle ne se lit pas, et
  chaque message de la capture, mot pour mot, à son code. De bout en bout :
  `tests/essais_lecture.rs`, `capture_relue`, `capture_rogne_l_ombre`,
  `capture_refuse_une_fenetre_reduite` et `capture_d_un_hote_fige_sort_en_3` : `largeur` et
  `hauteur` sont celles du PNG relu, `zone-cliente` celle de la fenêtre depuis le coin de l'image,
  et les deux messages, mot pour mot, à leur code.
- **Les gestes de l'automatisation** (« Les gestes de l'automatisation ») :
  `src/domaine/automatisation.rs`, `focaliser`, `defiler`,
  `choisir_attend_l_etat_avant_de_rebasculer`, `choisir_rebascule_un_etat_indetermine`,
  `choisir_sort_en_3_si_l_etat_ne_change_pas`, `choisir_sort_en_3_apres_deux_bascules`,
  `choisir_ne_decoche_jamais`, `choisir_choisit_un_bouton_radio`,
  `choisir_sonde_un_element_disparu` et `delai_pendant_le_geste_dit_qu_il_a_pu_agir` : chaque geste
  sort en 0 sans ligne ; la sonde relit l'état tout de suite puis toutes les 100 ms, 2 s au plus,
  après chaque bascule ; un état indéterminé, avant ou après la première bascule, se rebascule une
  fois ; un élément déjà coché ou choisi ne reçoit rien ; un élément disparu pendant la sonde sort
  en 2 sans attendre ; `defiler` vise le seul vertical. De bout en bout, contre WebView2 :
  `tests/essais_gestes.rs`, `invoquer_un_bouton`, `focaliser_porte_le_focus`,
  `choisir_coche_une_case`, `choisir_attend_une_case_lente`, `choisir_un_bouton_radio_par_dans`,
  `element_disparu_sort_en_2` et `defilables_et_defiler` : chaque geste sort en 0 sans ligne ;
  `choisir` coche une case décochée, et ne touche pas à une case cochée ; il sort en 0, sans la
  rebasculer, sur une case qui ne se coche que 300 ms après son clic (que la sonde attende, le
  domaine seul le prouve) ; il choisit un bouton radio, et, des trois boutons « Toutes » de la
  page, tous trois vidés d'abord, celui du groupe que `--dans` nomme, et lui seul : celui du
  milieu, puis le dernier ; une case que son clic retire de la page sort en 2 ; `defiler --a 100`
  mène le cadre en bas sans lui donner le focus, qu'il peut prendre. `invoquer`, `focaliser` et
  `choisir` sur une case y sont la première lecture de la page ; `defiler` ne l'est pas, qui suit
  `defilables`, ni le choix du bouton radio : dans l'arbre réduit que cette première lecture rend
  souvent, sans le rendre toujours, un bouton radio n'offre pas SelectionItem, `choisir` y sort en
  3, et l'essai attend d'abord que la lecture dise choisi le bouton coché au chargement (LE-3 du
  registre).
- **Les codes et les messages des gestes de l'automatisation** (« Les codes de sortie », « Les
  messages ») : `src/domaine/automatisation.rs`, `premier_plan_perdu_avant_le_geste`,
  `seconde_bascule_rejuge_le_premier_plan`, `invoquer_un_element_sans_le_geste_sort_en_3`,
  `choisir_sans_motif_sort_en_3`, `defiler`, `choisir_sort_en_3_si_l_etat_ne_change_pas`,
  `choisir_sort_en_3_apres_deux_bascules`, `delai_pendant_le_geste_dit_qu_il_a_pu_agir`,
  `element_disparu_sort_en_2`, `invoquer_un_element_inactif_sort_en_3` et
  `gestes_exigent_un_selecteur` : chaque message, mot pour mot, à son code, le refus du premier
  plan avec le compte des appels partis et prévus. De bout en bout : `tests/essais_gestes.rs`,
  `invoquer_un_element_sans_le_geste_sort_en_3`, `element_disparu_sort_en_2` et
  `defilables_et_defiler` : le motif Invoke ou Scroll absent au 3, l'élément disparu au 2, mot pour
  mot.
- **Les messages de KeePassXC** (« Les codes de sortie », « Les messages ») :
  `src/domaine/gestes.rs`, `keepassxc_refuse_un_texte_qui_porte_une_tabulation`,
  `keepassxc_refuse_taper_dans_un_champ_de_mot_de_passe`,
  `keepassxc_touche_dans_un_champ_de_mot_de_passe` et `keepassxc_focus_illisible_refuse` : les
  quatre messages, mot pour mot, au code 1, avec le compte des unités parties.
- **Les codes et les messages du pointeur** (« Les bornes », « Les codes de sortie », « Les
  messages ») : `src/domaine/pointeur.rs`, `point_hors_de_la_zone_cliente_sort_en_1`,
  `clic_refuse_un_point_hors_de_l_ecran`, `clic_refuse_un_point_recouvert_dans_le_domaine`,
  `zone_cliente_illisible_sort_en_3`, `pointeur_sans_dpi_par_ecran_sort_en_3`,
  `molette_s_arrete_quand_le_premier_plan_change`, `clic_insere_en_partie_relache_le_bouton` et
  `clic_non_insere_sort_en_3` : chaque message, mot pour mot, à son code, un point négatif refusé
  par le geste, le refus du premier plan avec le compte des crans partis. De bout en bout, à
  96 DPI seulement : `tests/essais_gestes.rs`, `clic_refuse_un_point_recouvert` et
  `clic_hors_de_la_zone_cliente_sort_en_1` : le point recouvert et le point hors de la zone cliente
  au 1, mot pour mot, ce dernier avec la taille de la zone que les essais lisent de leur côté.

## Révision

Si un usage par un programme, et non par une session, demande une sortie JSON (une piste).
