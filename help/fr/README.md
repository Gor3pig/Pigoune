# Guide d’utilisation de Pigoune

*[English version](../en/README.md)*

Pigoune range tous vos éléments graphiques (icônes, logos, illustrations) dans une seule bibliothèque bien organisée. Ce guide vous montre comment l’utiliser, de votre premier import aux réglages avancés.

<img src="../../data/screenshots/01.png" alt="La fenêtre principale de Pigoune : la barre latérale avec les collections et les tags, une grille d’icônes et les détails de l’élément sélectionné" width="800">

## Sommaire

**Découvrir**

- [Premiers pas](#premiers-pas) : créer une bibliothèque et y faire entrer des éléments
- [Organiser](#organiser) : collections, tags et favoris
- [Retrouver un élément](#retrouver-un-élément) : recherche, filtres et collections dynamiques
- [Regarder vos éléments](#regarder-vos-éléments) : la grille, la mosaïque, la liste et l’aperçu détaillé

**Utiliser**

- [Réutiliser vos éléments](#réutiliser-vos-éléments) : glisser, exporter, convertir, fonds d’écran
- [Capturer et annoter](#capturer-et-annoter) : captures d’écran et annotations
- [Corbeille et annulation](#corbeille-et-annulation) : rattraper une erreur

**Aller plus loin**

- [Votre bibliothèque](#votre-bibliothèque) : sauvegarde, stockage, santé, doublons, export
- [Préférences](#préférences) : les réglages
- [Raccourcis clavier](#raccourcis-clavier)
- [Questions et réponses](#questions-et-réponses)

## Premiers pas

> [!NOTE]
> Une **bibliothèque** est un dossier dans lequel Pigoune garde une copie de vos éléments. Créez-en une, puis importez-y vos fichiers.

### Créer une bibliothèque

Vous pouvez en créer autant que vous voulez, par exemple une par projet ou par client.

1. Sur la page d’accueil, choisissez **Nouvelle bibliothèque…**.
2. Donnez-lui un nom.
3. Choisissez où l’enregistrer.

Pour ouvrir une bibliothèque existante, choisissez **Ouvrir une bibliothèque…**.

### Passer d’une bibliothèque à l’autre

Pigoune rouvre la dernière bibliothèque utilisée à chaque démarrage, sauf si vous désactivez **Rouvrir la dernière bibliothèque** dans les préférences.

Quand une bibliothèque est ouverte, le menu principal permet de :

- choisir **Nouvelle bibliothèque…** ou **Ouvrir une bibliothèque…** pour passer à une autre ;
- choisir **Fermer la bibliothèque** pour revenir à la page d’accueil, que Pigoune affiche aussi au prochain lancement.

#### Bibliothèques récentes

**Bibliothèques récentes**, dans le menu principal, liste les dernières bibliothèques ouvertes, cinq par défaut. La page d’accueil les affiche aussi, pour en rouvrir une d’un clic. Une bibliothèque dont le dossier est absent, sur un disque débranché par exemple, reste dans la liste.

Pour nettoyer la liste, retirez une bibliothèque avec sa croix sur la page d’accueil, ou choisissez **Effacer la liste**, sur cette même page ou dans le menu. Seule la liste change : les bibliothèques elles-mêmes sont conservées.

### Importer des éléments

Il y a cinq façons de faire entrer des éléments.

| Façon | Comment |
|---|---|
| **Menu d’importation** | Cliquez sur **+** en haut de la barre latérale, puis choisissez **Importer des fichiers…** ou **Importer un dossier…**. <kbd>Ctrl</kbd>+<kbd>I</kbd> ouvre directement **Importer des fichiers…**. |
| **Glisser-déposer** | Glissez des fichiers ou des dossiers depuis Fichiers, le gestionnaire de fichiers de GNOME, sur la fenêtre, ou sur **Tout**, **Non classés** ou une collection de la barre latérale. |
| **Copier-coller** | Copiez des fichiers dans Fichiers, ou une image (une capture d’écran, une image d’une page web), puis appuyez sur <kbd>Ctrl</kbd>+<kbd>V</kbd> ou choisissez **Coller** dans le menu **+**. |
| **Depuis une page web** | Glissez une image d’une page web sur la fenêtre, ou sur une collection de la barre latérale. |
| **Ouvrir avec** | Dans Fichiers, faites un clic droit sur une ou plusieurs images, puis choisissez **Ouvrir avec Pigoune**. Elles entrent dans la bibliothèque, hors de toute collection, dans **Non classés**. |

Une image collée s’appelle **Image collée** suivie de la date et de l’heure ; vous pouvez la renommer ensuite.

Avec **Ouvrir avec**, Pigoune s’ouvre si besoin et affiche le rapport d’importation habituel. Si aucune bibliothèque n’est ouverte, les images attendent que vous en ouvriez ou en créiez une. Pigoune n’apparaît dans **Ouvrir avec** que pour les types de fichiers qu’il importe, sauf le PDF, pour ne jamais être proposé comme lecteur de PDF : glissez plutôt ces fichiers dans la fenêtre. Pigoune ne devient l’application par défaut que si vous le choisissez.

<details>
<summary>Ce que fournit le navigateur</summary>

Pigoune garde ce que le navigateur lui fournit : le fichier d’origine avec Chrome ou Brave, une copie PNG de l’image avec Firefox. Il nomme l’élément d’après le nom de fichier que le navigateur propose. Si ce que vous glissez ne contient aucune image, un message le dit.

Quand le navigateur donne aussi l’adresse web de l’image, Pigoune l’inscrit dans la **Source** de l’élément, si ce champ est vide. Ce qui suit un `?` dans l’adresse est laissé de côté, car cela peut contenir des informations privées. Rien n’est téléchargé.

</details>

#### Ce que Pigoune accepte

| Sujet | Règle |
|---|---|
| **Formats** | SVG, PNG, JPEG, WebP, AVIF, HEIC, JPEG XL, GIF, TIFF, BMP, ICO, PSD, Krita (KRA), OpenRaster (ORA), icônes macOS (ICNS), SVG compressé (SVGZ), TGA, DDS, QOI, OpenEXR (EXR), Radiance (HDR), GIMP (XCF), PDF, EPS et Adobe Illustrator (AI). |
| **Contrôles** | Chaque image est vérifiée avant d’être importée. Un fichier endommagé, ou qui ne peut pas être affiché, est signalé et refusé. Les fichiers d’un autre format sont laissés de côté, et le rapport d’importation les nomme (les 100 premiers) sous **Voir les fichiers d’un autre format**. |
| **Doublons** | Un fichier déjà présent n’est jamais copié deux fois. S’il est à la corbeille, l’importer le sort de la corbeille. |
| **Dossiers** | Quand vous importez un dossier, il devient une collection, comme ses sous-dossiers qui contiennent des images. Les fichiers cachés, les liens symboliques et les autres bibliothèques Pigoune qui s’y trouvent sont laissés de côté. Les bibliothèques Eagle aussi : exportez leurs images depuis Eagle, puis importez le dossier exporté. Des images prises à l’intérieur d’une autre bibliothèque Pigoune peuvent être importées, mais leurs tags, leurs crédits et leurs favoris ne suivent pas. |

Les photos HEIC s’affichent si le système sait les décoder. C’est toujours le cas avec le paquet Flatpak et l’AppImage.

Les fichiers Photoshop (PSD) s’affichent à partir de l’image fusionnée que Photoshop y enregistre : les calques ne sont pas montrés, les zones transparentes restent transparentes et le fichier lui-même reste intact. Pigoune lit les cas courants, en RVB, niveaux de gris, CMJN ou couleurs indexées, avec 8 ou 16 bits par couleur. Le CMJN est converti de façon simple, donc les couleurs peuvent différer un peu de celles de Photoshop. Un PSD que Pigoune ne sait pas dessiner, par exemple en 32 bits, ou enregistré sans **Maximiser la compatibilité** dans Photoshop (il ne contient alors aucune image fusionnée), est quand même importé : il montre une image de remplacement et l’aperçu en donne la raison. Un PSD endommagé est refusé.

Les fichiers Krita (KRA) et OpenRaster (ORA) s’affichent à partir de l’image fusionnée qu’ils contiennent, ou de leur petit aperçu quand ils n’en ont pas : les calques ne sont pas montrés et le fichier reste intact.

Pour ces trois formats, une copie, un export ou un fond d’écran utilise l’image fusionnée, et glisser le fichier vers une autre application donne le fichier lui-même.

Une icône macOS (ICNS) s’affiche à partir de sa plus grande image, et les tailles qu’elle contient sont listées. Les anciennes icônes, limitées à 128 pixels, sont prises en charge aussi. Un fichier qui ne contient aucun type d’image connu est importé quand même, avec la même image de remplacement. Un SVG compressé (SVGZ) reste net à toutes les tailles, comme un SVG.

Les fichiers de textures et de rendus (TGA, DDS, QOI, EXR et HDR) sont dessinés par le système. Un fichier TGA n’a pas de signature fiable : Pigoune ne l’accepte que si son en-tête est plausible et si son nom se termine par `.tga`. Un fichier DDS doit être d’un des types compressés courants (DXT). Les images EXR et HDR peuvent être plus lumineuses qu’un écran : leurs zones les plus claires peuvent alors perdre des détails. Un fichier que le système ne sait pas dessiner est refusé comme toute image qui ne peut pas être affichée.

Les fichiers GIMP (XCF) ne contiennent aucune image fusionnée : Pigoune les dessine lui-même à partir de leurs calques, groupes et masques, avec les modes de fusion de GIMP (Multiplier, Écran, Superposer et les autres). Quelques fonctions rares ne sont pas reproduites, comme les modes Effacer la couleur et Dissoudre ou les filtres non destructifs de GIMP 3 : l’aperçu indique alors qu’il est approché. Le fichier reste intact, et une copie, un export ou un fond d’écran utilise l’image dessinée.

Les fichiers PDF, EPS et Adobe Illustrator (AI) sont dessinés par Ghostscript, un programme à part, qui ne lit que le fichier à dessiner et ne peut modifier aucun de vos fichiers. Il est inclus dans le Flatpak et l’AppImage ; les paquets DEB et RPM l’installent normalement avec Pigoune. S’il manque, ces fichiers ne peuvent pas être affichés. Seule la première page est montrée (le nombre de pages figure dans les détails). Elle est redessinée quand vous zoomez, comme un SVG, et reste donc nette jusqu’à un très fort zoom : une page de PDF a un fond blanc, un dessin EPS ou AI un fond transparent. Un PDF protégé par un mot de passe est importé mais ne peut pas être affiché, et l’aperçu le dit. Un fichier endommagé est refusé.

Si vous importez dans une collection un fichier déjà présent, l’élément existant est ajouté à cette collection et reste dans les autres. S’il était à la corbeille, il est restauré et n’appartient alors qu’à cette collection.

> [!TIP]
> Vos fichiers d’origine ne sont jamais modifiés ni déplacés. Vous pouvez les supprimer une fois importés.

#### Où vont les fichiers

Les fichiers sont importés dans la vue que vous regardez.

| Vue | Ce qui se passe |
|---|---|
| **Tout** et **Non classés** | Les fichiers sont gardés sans collection. |
| Une collection sélectionnée | La collection les reçoit. |
| Favoris, tags, collections dynamiques, corbeille | Ils ne font que montrer des éléments : l’import y est désactivé. |

*Voir aussi : [Organiser](#organiser), [Votre bibliothèque](#votre-bibliothèque).* · [Retour au sommaire](#sommaire)

## Organiser

Les collections, les tags et les favoris gardent votre bibliothèque bien rangée. Utilisez ceux qui correspondent à votre façon de penser.

### Les collections

Les collections fonctionnent comme des dossiers et peuvent contenir d’autres collections. Ouvrir une collection montre aussi les éléments de ses sous-collections.

#### Créer et gérer

Créez une collection avec le bouton **+** à côté de **Collections**, dans la barre latérale.

Faites ensuite un clic droit dessus pour y créer une sous-collection, la renommer (<kbd>F2</kbd>), la personnaliser, la déplacer avec **Déplacer vers…** (dans une autre collection ou au premier niveau), l’exporter avec **Exporter la collection…** ou la supprimer. Le menu du clic droit d’un tag fonctionne de la même façon, sans **Personnaliser…** ni l’export.

| Pour… | Faites ceci |
|---|---|
| **Personnaliser** | Clic droit, **Personnaliser…**, choisissez une couleur et une icône, puis **Enregistrer**. **Par défaut** remet le dossier gris. |
| **Réorganiser** | Glissez les collections dans la barre latérale, ou triez-les par nom ou par date de création avec le bouton **⋮** à côté de **Collections**. |
| **Replier** | Cliquez sur le titre d’une section de la barre latérale, ou appuyez sur <kbd>Entrée</kbd> quand il est sélectionné au clavier. Pigoune retient les sections repliées. |

**Non classés** regroupe les éléments qui n’appartiennent à aucune collection.

#### Mettre des éléments dans des collections

| Pour… | Faites ceci |
|---|---|
| **Déplacer** des éléments dans une collection | Glissez-les dessus depuis la grille, ou utilisez **Collections**, puis **Déplacer vers une collection…** dans le menu du clic droit, depuis **Tout**, **Non classés** ou une collection. |
| **Ajouter** des éléments sans les retirer de leur place | Maintenez <kbd>Ctrl</kbd> pendant le glisser, ou utilisez **Ajouter à une collection…** dans le menu du clic droit. Les dernières collections utilisées viennent en tête, et taper un nouveau nom propose de créer la collection avec ces éléments dedans. |
| **Retirer** des éléments de la collection affichée | Utilisez **Collections**, puis **Retirer de la collection « … »** dans le menu du clic droit, qui affiche le nom de la collection. |
| **Retirer** des éléments de toutes les collections | Utilisez **Collections**, puis **Retirer de toutes les collections** dans le menu du clic droit, ou glissez-les sur **Non classés**. Si la collection affichée est leur seule collection, le menu ne propose que **Retirer de la collection « … »**. |

Un élément peut appartenir à plusieurs collections. Le retirer de l’une le garde dans la bibliothèque et dans ses autres collections.

Quand vous déplacez un élément depuis **Tout** vers une collection, il quitte toutes ses autres collections : maintenez <kbd>Ctrl</kbd> pour les garder. Quand vous le glissez depuis une collection, il ne quitte que celle-ci et ses sous-collections. Depuis **Favoris**, un tag, une collection dynamique ou une recherche étendue à **Partout**, le glisser l’ajoute seulement à la nouvelle collection.

Pendant le glisser, le pointeur indique ce que vous faites : une flèche simple pour un déplacement, un **+** pour un ajout. Il change dès que vous appuyez sur <kbd>Ctrl</kbd> ou le relâchez.

> [!WARNING]
> Quand vous supprimez une collection, ses sous-collections le sont aussi, et les éléments qui n’appartenaient qu’à elles partent dans la corbeille. Ceux qui appartiennent aussi à une autre collection y restent.

#### Ranger une collection dans l’ordre voulu

<img src="../../data/screenshots/18.png" alt="Une illustration de renard glissée entre deux autres dans une collection, avec un trait bleu qui montre où elle ira" width="720">

1. Ouvrez une collection, puis choisissez **Ordre personnalisé** dans le menu du bouton de tri. L’ordre affiché sert de point de départ.
2. Glissez les éléments à l’endroit voulu, dans la grille, la mosaïque ou la liste : un trait bleu montre où ils iront. Plusieurs éléments sélectionnés se déplacent ensemble.

Sans la souris, utilisez **Avancer d’une place** et **Reculer d’une place**, sous **Collections** dans le menu du clic droit, ou <kbd>Alt</kbd>+<kbd>←</kbd> et <kbd>Alt</kbd>+<kbd>→</kbd>.

Chaque collection a son propre ordre, et les autres vues gardent le leur. Les nouveaux éléments vont à la fin. Choisir un autre tri met votre ordre de côté sans le perdre : choisissez de nouveau **Ordre personnalisé** pour le retrouver. Chaque déplacement peut être annulé.

### Les tags

Un tag est un mot-clé qui décrit un élément. Les tags peuvent être imbriqués, comme *Sujet › Animaux › Chèvre*.

#### Écrire et ajouter des tags

Un tag est un seul mot de 20 caractères au plus. Pour réunir plusieurs mots, utilisez un tiret (*flat-design*).

La barre d’espace ou une virgule termine le tag en cours de saisie, ce qui permet d’en saisir plusieurs à la fois.

| Pour ajouter des tags… | Faites ceci |
|---|---|
| **Depuis le panneau de détails** | Cliquez sur le bouton **+** à côté des tags. |
| **Depuis le menu** | Choisissez **Ajouter un tag…** dans le menu du clic droit. |
| **En glissant** | Glissez des éléments sur un tag de la barre latérale. |

Maintenez les éléments glissés une seconde au-dessus d’un tag qui a des sous-tags : ce tag s’ouvre, et vous pouvez les déposer sur l’un de ses sous-tags. La barre latérale retrouve ensuite son affichage précédent.

#### Parcourir les tags dans la barre latérale

La barre latérale montre les tags en pastilles avec leur nombre d’éléments.

- Cliquez sur une pastille pour voir tous ses éléments.
- Faites un clic droit dessus pour la renommer ou la supprimer.
- Au-delà de douze tags, **+ N autres** affiche la suite.

Si vous donnez à un tag le nom d’un autre tag du même niveau, Pigoune propose de les fusionner.

#### Les tags imbriqués

Tapez un chemin avec une barre oblique, par exemple `animaux/chèvre`, pour créer ou réutiliser chaque niveau. Chaque niveau est un seul mot de 20 caractères au plus.

| Sujet | Fonctionnement |
|---|---|
| **Suggestions** | Taper `animaux/` propose ses sous-tags, et chaque suggestion montre ses parents. |
| **Nom simple** | Un nom simple validé par <kbd>Entrée</kbd>, la barre d’espace ou une virgule réutilise le tag de ce nom où qu’il soit. Si plusieurs tags le portent, choisissez le bon dans la liste. |
| **Même nom** | Le même nom peut exister dans deux branches différentes, mais pas deux fois au même niveau. |
| **Recherche** | Chercher le nom d’un parent trouve aussi les éléments de ses sous-tags. |

<img src="../../data/screenshots/10.png" alt="Des tags imbriqués niveau par niveau dans la barre latérale, avec le chemin Tags, subject, animals au-dessus des pastilles" width="720">

#### Se déplacer dans les tags imbriqués

La section Tags de la barre latérale reflète toujours ce qu’affiche la grille.

| Geste | Résultat |
|---|---|
| Cliquer sur le nom d’une pastille | La grille affiche ce tag avec les éléments de ses sous-tags, et ses sous-tags s’ouvrent dans la barre latérale. |
| Cliquer sur le chemin au-dessus des pastilles | Vous remontez. **Tags** revient au premier niveau et affiche de nouveau toute la bibliothèque. |
| Choisir autre chose dans la barre latérale | La section Tags revient au premier niveau. |

La pastille de recherche et les messages nomment un tag avec son chemin complet, par exemple *sujet › animaux*. Si certains des éléments que vous aviez sélectionnés ne sont pas dans la nouvelle vue, un court message dit combien.

#### Réorganiser les tags

Le clic droit sur un tag, ou un appui long sur un écran tactile, propose **Nouveau sous-tag…**, **Renommer…**, **Déplacer vers…**, **Fusionner dans…** et **Supprimer…**. Vous pouvez aussi glisser une pastille sur un autre tag, sur un niveau du chemin ou sur **Tags** pour la déplacer.

Chaque changement s’annule. Quand vous supprimez un tag qui a des sous-tags, vous choisissez de les supprimer aussi ou de les remonter d’un niveau.

<details>
<summary>Si vous supprimez le tag affiché</summary>

Pigoune affiche son parent, et l’annulation vous ramène sur le tag.

</details>

> [!NOTE]
> Si vous avez utilisé une version de Pigoune antérieure à la 2.5, vos tags sont devenus des tags de premier niveau : rien n’a été perdu.

### Les favoris

Les favoris ont leur propre entrée dans la barre latérale. Pour y ajouter un élément :

- cliquez sur l’étoile à côté de son nom, dans le panneau de détails ;
- appuyez sur <kbd>Ctrl</kbd>+<kbd>D</kbd> ;
- ou glissez des éléments sur **Favoris** dans la barre latérale.

### Noms, notes et crédits

Dans le panneau de détails :

| Quoi | Comment |
|---|---|
| **Renommer** | Cliquez sur le nom de l’élément, ou appuyez sur <kbd>F2</kbd>. |
| **Note et crédits** | Écrivez une note et indiquez la source, la licence et l’auteur, ce qui est utile pour réutiliser l’élément. |
| **Fichier** | Indique quand l’élément a été ajouté, le nom du fichier d’origine et, quand elles sont connues, les dates de création et de dernière modification du fichier. |
| **Actions rapides** | Sous le nom, **Ouvrir avec…**, **Copier** et **Exporter…** agissent directement sur l’élément. |

Chaque section se replie et se déplie d’un clic sur son titre. Le titre affiche aussi un court résumé. Pigoune retient celles qui sont ouvertes.

### Plusieurs éléments à la fois

Sélectionnez plusieurs éléments avec <kbd>Ctrl</kbd>+clic, <kbd>Maj</kbd>+clic, un rectangle tracé depuis un espace vide de la grille, ou <kbd>Ctrl</kbd>+<kbd>A</kbd>.

Le panneau de détails affiche alors un résumé et permet de changer les favoris, les tags, la source, la licence et l’auteur de tous. Le glisser et le menu du clic droit agissent sur toute la sélection.

#### Remplir la source, la licence et l’auteur

Le panneau de détails d’une sélection montre **Source**, **Licence** et **Auteur**. Une valeur commune à tous les éléments s’affiche. Sinon, le champ est vide et son titre indique *valeurs différentes*.

- Tapez une valeur puis appuyez sur <kbd>Entrée</kbd>, ou quittez le champ : elle remplace celle de tous les éléments sélectionnés. Un message le confirme, avec un bouton **Annuler**.
- Un champ que vous ne touchez pas ne change rien.
- Pour vider un champ aux valeurs différentes, tapez d’abord une valeur, validez, puis effacez-la.

La note n’y figure pas : elle se remplit élément par élément.

#### Renommer plusieurs éléments

Appuyez sur <kbd>F2</kbd>, ou faites un clic droit et choisissez **Renommer N éléments…**, pour renommer d’un coup tous les éléments sélectionnés. Une fenêtre propose trois modes :

<img src="../../data/screenshots/16.png" alt="La fenêtre pour renommer huit éléments en mode Numéroter, avec le nom de base, le séparateur et l’aperçu des nouveaux noms" width="720">

| Mode | Ce qu’il fait |
|---|---|
| **Remplacer** | Remplace un morceau de texte dans chaque nom. Remplissez **Texte à chercher** et **Remplacer par**, puis activez **Respecter la casse** pour distinguer les majuscules des minuscules. |
| **Ajouter** | Ajoute un **Texte à ajouter** avant ou après chaque nom (**Position**). |
| **Numéroter** | Donne à chaque élément le même **Nom de base** et un numéro, placé avant ou après le nom (**Position**). Choisissez le **Séparateur**, le premier numéro avec **Commencer à**, et le nombre de **Chiffres** du numéro, complété par des zéros si besoin (*001*). Activez **Conserver les noms actuels** pour ajouter seulement le numéro, sans changer les noms. |

L’**Aperçu** liste chaque nom avant et après le changement, et indique combien d’éléments seront renommés. **Renommer** est désactivé si un nom risque de devenir vide. Deux éléments peuvent finir avec le même nom.

Seul le nom affiché dans Pigoune change, jamais le fichier d’origine. Un seul <kbd>Ctrl</kbd>+<kbd>Z</kbd> annule tout le renommage, et <kbd>Ctrl</kbd>+<kbd>Maj</kbd>+<kbd>Z</kbd> le refait.

> [!TIP]
> Un tag porté par une partie seulement des éléments sélectionnés est entouré de pointillés, avec son nombre (par exemple 2/5). Cliquez sur son nom pour l’ouvrir, ou sur le petit **+** à côté pour l’ajouter à tous.

*Voir aussi : [Retrouver un élément](#retrouver-un-élément), [Corbeille et annulation](#corbeille-et-annulation).* · [Retour au sommaire](#sommaire)

## Retrouver un élément

Cherchez par mots, affinez la grille avec des filtres, et enregistrez une recherche qui se tient à jour toute seule.

### La recherche

Cliquez dans le champ de recherche, appuyez sur <kbd>Ctrl</kbd>+<kbd>F</kbd>, ou commencez simplement à taper.

Pigoune cherche dans les noms, les tags, les notes, les sources, les licences et les auteurs. Il cherche aussi dans le nom que le fichier portait à l’import, sans son extension, et dans le nom des collections où l’élément est rangé, parents compris : taper le nom d’un client retrouve tout ce que contient sa collection. Il ignore les majuscules, les accents et les ligatures (*coeur* trouve *cœur*), et un fragment de mot suffit : `chat` trouve aussi *château*.

La recherche ne porte pas sur le format. Pour ne garder que les SVG, par exemple, utilisez le bouton **Filtres**.

#### Le texte des images

Pigoune peut aussi chercher le texte contenu dans vos images.

Pour cela, activez **Préférences › Comportement › Rechercher le texte des images** et, dans **Langues à lire**, choisissez les langues de ce texte. Pigoune lit alors vos images discrètement en arrière-plan, plus lentement pendant que vous utilisez l’application, et uniquement sur votre ordinateur : rien n’est envoyé nulle part.

La progression apparaît dans la petite barre au-dessus de **Corbeille**, dans la barre latérale, et dans **Gérer la bibliothèque**, sous **Résumé**. Une recherche affichée se complète d’elle-même au fil de la lecture. Pour relire toutes les images, utilisez **Relire…** sous **Stockage**.

Quand vous sélectionnez une image, la section **Texte dans l’image** des détails montre ce qui a été lu : vous voyez pourquoi elle a été trouvée, et vous pouvez sélectionner le texte et le copier.

Les images annotées sont lues telles que vous les voyez, avec leurs annotations et leur rognage. Le texte que vous écrivez dans une annotation est trouvé lui aussi, et Pigoune relit l’image chaque fois que vous enregistrez ses annotations. Le texte flouté, pixelisé, recouvert ou coupé par le rognage n’est plus trouvé.

- Les mots d’au moins quatre lettres sont aussi trouvés à l’intérieur de mots plus longs. Les plus courts ne sont trouvés qu’au début d’un mot, pour que `art` ne trouve pas *partir*.
- Le texte imprimé est bien lu, même petit, un peu penché, un peu flou, dans l’ombre ou clair sur fond sombre. L’écriture à la main, les lettres décoratives et le texte très flou ou très déformé sont souvent manqués. Quand Pigoune n’est pas sûr d’un mot, il l’écarte plutôt que d’en afficher un faux.
- Une image qui ne contient qu’une ou deux lettres ou chiffres, comme `A4` ou `42`, est considérée comme sans texte : des lettres isolées sont trop souvent vues par erreur dans les photos.
- Ne choisissez que les langues utiles : chacune ralentit la lecture. La langue de l’interface est privilégiée quand elle en fait partie. Changer ce choix relit toutes les images.
- Désactiver l’option efface le texte déjà lu. Dans la bibliothèque ouverte, c’est fait au bout d’une dizaine de secondes, dès que vous laissez Pigoune tranquille un instant. Le texte lu dans vos autres bibliothèques est effacé à leur prochaine ouverture. Vos images, annotations et tags ne sont pas touchés. Si vous réactivez l’option plus tard, toutes les images sont relues.
- La fonction est désactivée par défaut. Le Flatpak et l’AppImage contiennent tout le nécessaire. Les paquets DEB et RPM installent normalement Tesseract et ses langues avec Pigoune ; si le réglage est grisé, installez-les depuis votre distribution. Ils utilisent des fichiers de langue plus légers que le Flatpak et l’AppImage, et se trompent donc un peu plus souvent.
- Tant que la recherche dans le texte des images est désactivée, la première recherche sans résultat propose de l’activer sur place. Ensuite, une courte ligne rappelle où se trouve l’option.
- Seule la première page d’un fichier PDF, EPS ou Illustrator est lue.
- La lecture se met en pause quand l’ordinateur économise l’énergie, puis reprend d’elle-même.
- Une sauvegarde ne contient pas le texte lu : une bibliothèque restaurée relit ses images.
- Une image dont le fichier est inaccessible, ou trop longue à lire, est laissée de côté et réessayée plus tard.

#### Où il cherche

Une petite pastille au début du champ de recherche indique où Pigoune cherche : **Partout**, ou le nom de l’entrée sélectionnée dans la barre latérale. Cliquez dessus pour choisir **Dans toute la bibliothèque** ou **Dans**, suivi du nom de l’entrée.

- Si vous choisissez une entrée de la barre latérale pendant une recherche dans toute la bibliothèque, la recherche se limite à cette entrée. Dès que vous tapez de nouveau, elle porte à nouveau sur toute la bibliothèque.
- Dans **Tout**, la corbeille et les collections dynamiques, la pastille reste sans menu, car la recherche y porte toujours sur le même ensemble.

Dans une fenêtre étroite, le champ laisse la place à une loupe en haut à droite. Cliquez dessus, appuyez sur <kbd>Ctrl</kbd>+<kbd>F</kbd> ou commencez à taper : une barre de recherche pleine largeur s’ouvre sous la barre de titre, avec la même pastille et le bouton **Filtres**. <kbd>Échap</kbd> la ferme et efface la recherche.

#### Plusieurs mots

| Vous tapez | Pigoune trouve |
|---|---|
| `logo chèvre` | Les éléments qui contiennent *logo* **et** *chèvre*, même à des endroits différents |
| `logo, chèvre` | Les éléments qui contiennent *logo* **ou** *chèvre* |
| `logo rouge, chèvre` | Ce qui contient à la fois *logo* et *rouge*, ou bien *chèvre* |
| `logo -chèvre` | Les éléments qui contiennent *logo*, **sauf** ceux qui contiennent *chèvre* |
| `#chat` | Les éléments qui portent exactement le tag *chat*, ou un de ses sous-tags, et non *château* |
| `logo -#chat` | Les éléments qui contiennent *logo*, **sauf** ceux qui portent le tag *chat* |

La **barre d’espace** veut dire *et*, la **virgule** veut dire *ou*. Les virgules découpent la recherche en groupes : un élément est trouvé dès qu’il contient tous les mots d’un groupe, où que ces mots se trouvent. Par exemple, *logo* peut être dans le nom et *chèvre* dans un tag.

Le **tiret** compte seulement quand il est collé au début d’un mot : *porte-clés* reste un mot ordinaire. Si aucun tag ne porte le nom tapé après **#**, Pigoune cherche ce texte tel quel, par exemple un code de couleur comme `#ffcc00`.

#### Les pastilles de mots

À partir de deux mots, les mots apparaissent en pastilles sous le champ de recherche, reliées par **et** ou **ou**. Un mot écarté par un tiret s’affiche même s’il est seul, sous la forme *sans chèvre*.

- Cliquez sur un **ou** pour réunir les deux groupes voisins.
- Cliquez sur un **et** pour couper le groupe en deux à cet endroit.
- Cliquez sur la croix d’une pastille pour retirer son mot.

Dans `logo rouge, chèvre`, cliquer sur le **ou** donne `logo rouge chèvre` (les trois mots sont exigés). Cliquer sur le **et** donne `logo, rouge, chèvre` (un seul suffit).

Les mêmes pastilles apparaissent sous **Mots à rechercher** dans la fenêtre des collections dynamiques. Une recherche utilise 8 mots au maximum : les suivants sont ignorés, et les pastilles l’indiquent.

### Les filtres

Le bouton **Filtres** affine la grille par type, favoris, couleur, orientation et date d’ajout. Il retrouve aussi les éléments encore sans tag ou sans licence, et les images que vous avez annotées. Les filtres s’ajoutent à votre recherche et les uns aux autres.

<img src="../../data/screenshots/02.png" alt="Le menu Filtres ouvert au-dessus de la grille, avec les types, les orientations et une rangée de couleurs" width="720">

#### Types et favoris

Cochez un ou plusieurs formats pour ne garder que ceux-là, par exemple SVG. **Favoris seulement** garde vos favoris.

#### Couleurs

Pigoune note les couleurs principales de chaque élément, jusqu’à trois qui couvrent chacune au moins 15 % de l’image visible, sans compter les zones transparentes. **Filtres** propose treize couleurs : choisissez rouge et bleu pour voir les éléments surtout rouges ou bleus.

La dernière pastille, arc-en-ciel, ouvre le sélecteur de couleur de GNOME pour choisir n’importe quelle couleur, par exemple la couleur exacte d’une charte graphique. Pigoune garde alors les éléments dont une couleur principale en est proche. Un nouveau clic sur la pastille la retire.

Les couleurs s’ajoutent aux types et aux favoris : rouge et SVG montrent les SVG rouges.

Dès que deux couleurs sont choisies, **Avec toutes ces couleurs** ne garde que les éléments qui les ont toutes. Sans cette case, une seule suffit.

> [!NOTE]
> À la première ouverture d’une ancienne bibliothèque, ses éléments sont analysés en arrière-plan pendant que vous continuez à travailler. Un élément pas encore analysé ne correspond à aucune couleur.

#### Orientation et taille d’écran

**Orientation** garde les éléments au format **Paysage**, **Portrait** ou **Carré**. Choisissez-en deux pour voir les deux. Une image compte comme carrée quand ses côtés diffèrent de 5 % au plus.

**Adapté à mon écran** garde les images au moins aussi grandes que l’écran où se trouve Pigoune, en pixels réels, en largeur comme en hauteur, par exemple 1920 × 1080 ou plus. Elles remplissent l’écran sans être agrandies, donc sans flou. Les fichiers vectoriels (SVG, SVGZ, PDF, EPS et AI) sont toujours écartés.

> [!TIP]
> **Paysage** et **Adapté à mon écran** ensemble trouvent de bons fonds d’écran.

#### Tags, licence et annotations

| Case | Ce qu’elle garde |
|---|---|
| **Sans tag** | Les éléments qui n’ont aucun tag. Quand vous refermez la fenêtre des tags, ceux que vous venez de taguer quittent la liste. |
| **Sans licence** | Les éléments dont la licence est vide. Un élément complété reste affiché jusqu’au prochain changement de filtre ou de recherche, pour remplir ses autres champs tranquillement. |
| **Annotées** | Les images que vous avez annotées. |

#### Date d’ajout

Sous **Ajouté**, choisissez **7 jours**, **30 jours** ou **Cette année** pour ne garder que les derniers imports. Un nouveau clic sur la même période l’enlève.

### Chercher depuis GNOME

Appuyez sur la touche <kbd>Super</kbd> (la touche Windows sur la plupart des claviers) pour ouvrir la vue d’ensemble de GNOME, puis tapez : Pigoune propose les éléments qui correspondent, avec un petit aperçu de chacun. Il cherche les mêmes choses que le champ de recherche de Pigoune.

Avec le Flatpak, Pigoune n’est pas au départ dans la recherche de GNOME : ouvrez **Paramètres**, puis **Recherche**, et activez **Pigoune**. Avec les paquets DEB et RPM, il y est tout de suite. L’AppImage n’y apparaît pas.

- Cliquez sur un résultat : Pigoune s’ouvre sur **Tout** avec cet élément sélectionné.
- Cliquez sur le nom **Pigoune** au-dessus des résultats : Pigoune s’ouvre avec vos mots déjà saisis dans le champ de recherche.

Pigoune n’a pas besoin d’être ouvert. Il cherche dans la bibliothèque qu’il ouvre au démarrage, la dernière utilisée, et ne montre que les éléments hors de la corbeille. Pour retirer Pigoune de la recherche de GNOME, utilisez le même interrupteur dans **Paramètres**, puis **Recherche**.

### Aller à une collection ou à un tag

Cliquez sur la cible en haut de la barre latérale, à côté du menu principal, ou appuyez sur <kbd>Ctrl</kbd>+<kbd>G</kbd>. Tapez quelques lettres d’un nom, puis appuyez sur <kbd>Entrée</kbd> : Pigoune ouvre cette collection, cette collection dynamique ou ce tag, sans avoir à le chercher dans la barre latérale. Tapez d’abord **#** pour ne voir que les tags. Les collections dynamiques et les tags que vous masquez dans les [Préférences](#options-de-la-barre-latérale) ne sont pas proposés. Quand une collection ou un tag est rangé dans un autre, une petite ligne grise sous son nom indique où. Pour fermer la fenêtre sans rien choisir, cliquez en dehors ou appuyez sur <kbd>Échap</kbd>.

### Savoir où est rangé un élément

Regardez **Collections** dans la section **Organisation** du panneau de détails. Un clic sur une collection l’ouvre dans la barre latérale et met l’élément en évidence. Un clic sur un tag fonctionne de la même façon.

**Couleurs détectées** montre les couleurs principales trouvées par Pigoune. Pour ne garder que les éléments d’une couleur, utilisez le bouton **Filtres**.

### Les collections dynamiques

Une collection dynamique est une recherche enregistrée qui se tient à jour toute seule : elle affiche toujours les éléments qui correspondent à ses critères, y compris ceux que vous importez plus tard. Par exemple, *tous mes SVG favoris* ou *toutes les images en paysage adaptées à mon écran*.

Elle cherche dans toute la bibliothèque, ou dans une seule collection si vous préférez, et jamais dans la corbeille. On ne peut pas déposer d’éléments sur une collection dynamique, puisque son contenu suit ses critères.

<img src="../../data/screenshots/07.png" alt="La fenêtre de création d’une collection dynamique, avec un nom, les mots à rechercher en pastilles et les filtres" width="720">

#### Créer une collection dynamique

1. Cliquez sur le bouton **+** à côté de **Collections dynamiques** dans la barre latérale. La fenêtre est préremplie avec la recherche et les filtres en cours, et avec **Favoris seulement** quand **Favoris** est ouvert.
2. Donnez-lui un nom.
3. Sous **Rechercher dans**, choisissez **Toute la bibliothèque** ou une collection. La collection affichée est déjà choisie, sauf si votre recherche porte sur **Partout**. Ses sous-collections sont comprises.
4. Choisissez au moins un critère : des mots à rechercher, ou n’importe quel filtre du bouton **Filtres**, par exemple un type, une couleur, **Sans tag** ou une période d’ajout.

**Mots à rechercher** fonctionne comme le champ de recherche : espaces et virgules, et pastilles dont les **et** et les **ou** coupent ou réunissent les groupes. **Adapté à mon écran** suit l’écran où se trouve Pigoune au moment où vous ouvrez la collection dynamique.

Si vous supprimez la collection dans laquelle elle cherche, la collection dynamique reste mais n’affiche plus rien, et dit pourquoi. Annulez la suppression, ou choisissez un autre endroit avec **Modifier…**.

#### Utiliser et gérer

| Pour… | Faites ceci |
|---|---|
| **L’ouvrir** | Cliquez dessus dans la barre latérale. Vous pouvez encore chercher à l’intérieur. |
| **La modifier** | **Modifier…** dans son menu du clic droit, ou <kbd>F2</kbd>. |
| **La supprimer** | **Supprimer…**. Seule la recherche enregistrée disparaît : les éléments restent dans la bibliothèque. |
| **Les réorganiser** | Glissez-les dans la barre latérale, ou triez-les par nom ou par date de création avec le bouton **⋮** à côté de leur titre. |

*Voir aussi : [Organiser](#organiser), [Regarder vos éléments](#regarder-vos-éléments).* · [Retour au sommaire](#sommaire)

## Regarder vos éléments

Parcourez les éléments en grille, en mosaïque ou en liste, puis ouvrez l’aperçu détaillé pour examiner un élément de près. Les trois boutons à côté du bouton de tri, ou <kbd>Ctrl</kbd>+<kbd>1</kbd>, <kbd>Ctrl</kbd>+<kbd>2</kbd> et <kbd>Ctrl</kbd>+<kbd>3</kbd>, font passer de la **Vue en grille** à la **Vue en mosaïque** et à la **Vue en liste**. Pigoune se souvient de votre choix.

### La grille

- **Taille** : changez la taille des vignettes avec le curseur ou les boutons - et + au-dessus de la grille (seuls les boutons restent quand la fenêtre n’est pas assez large), avec <kbd>Ctrl</kbd>+<kbd>+</kbd> et <kbd>Ctrl</kbd>+<kbd>-</kbd>, ou en tournant la molette de la souris avec <kbd>Ctrl</kbd> enfoncée. Le curseur fixe la taille minimale : les vignettes grandissent légèrement pour que chaque rangée occupe toute la largeur de la fenêtre.
- **Tri** : le bouton de tri ordonne la grille par date d’ajout, nom, type, dimensions, poids, date de création, date de modification, tags, collections ou favori. **Ordre inverse**, dans le même menu, classe dans l’autre sens. Dans une collection, **Ordre personnalisé** permet de [ranger les éléments soi-même](#ranger-une-collection-dans-lordre-voulu).
- **Noms** : un nom trop long est coupé au milieu, pour que son début et sa fin restent visibles.
- **Position** : quand vous revenez dans une vue, Pigoune retrouve l’endroit où vous l’aviez laissée, tant que rien n’est cherché ni filtré et que l’ordre est le même.
- **Animations** : les GIF, PNG et WebP animés s’animent au survol, sauf si votre système est réglé pour réduire les animations.

### La mosaïque

La mosaïque montre les vignettes avec leurs vraies proportions, rangées sur des lignes qui remplissent la largeur de la fenêtre : les images larges et hautes se côtoient sans marges vides. Elle n’affiche aucun nom : survolez une vignette pour lire son nom, ou regardez le panneau de détails.

<img src="../../data/screenshots/14.png" alt="La mosaïque d’une collection de fonds d’écran larges, hauts et carrés, rangés en lignes complètes sans marges" width="720">

- **Sélectionner** : le clic, <kbd>Ctrl</kbd>+clic et <kbd>Maj</kbd>+clic fonctionnent comme dans la grille. Pour sélectionner plusieurs vignettes d’un coup, appuyez sur un espace vide et tracez un rectangle ; gardez <kbd>Ctrl</kbd> enfoncée pour ajouter à la sélection.
- **Clavier** : les flèches passent d’une vignette à l’autre (<kbd>Haut</kbd> et <kbd>Bas</kbd> vont à la vignette la plus proche de la ligne du dessus ou du dessous), <kbd>Début</kbd> et <kbd>Fin</kbd> mènent à la première et à la dernière vignette, <kbd>Page préc.</kbd> et <kbd>Page suiv.</kbd> avancent d’un écran, <kbd>Espace</kbd> ouvre l’aperçu et <kbd>F2</kbd> renomme.
- **Mêmes actions que la grille** : le menu du clic droit, le glisser vers une collection ou hors de Pigoune, et la suppression fonctionnent de la même façon.
- **Taille et espacement** : la hauteur des lignes (Petite, Moyenne ou Grande) et l’espace entre les vignettes (Serré, Normal ou Aéré) se règlent dans les [Préférences](#affichage). <kbd>Ctrl</kbd>+<kbd>+</kbd> et <kbd>Ctrl</kbd>+<kbd>-</kbd>, ou la molette de la souris avec <kbd>Ctrl</kbd> enfoncée, passent d’une taille à l’autre.

### La liste

La liste montre un élément par ligne, avec sa vignette et ses détails en colonnes.

<img src="../../data/screenshots/15.png" alt="La liste avec les colonnes Nom, Type, Dimensions, Poids, Modifié, Tags et Favori, les tags affichés en petites pastilles" width="720">

- **Colonnes** : Vignette, Nom, Type, Dimensions, Poids, Date d’ajout et Favori sont affichées au départ. Un clic droit sur un titre de colonne permet d’afficher ou de masquer des colonnes, dont **Tags**, **Collections**, **Créé** et **Modifié**, ou de les réinitialiser. Faites glisser le bord d’un titre pour redimensionner une colonne. Le choix des colonnes et leur largeur sont mémorisés.
- **Tags** : ils apparaissent en petites pastilles. Celles qui tiennent sont affichées, suivies d’un compte comme **+2** ; survolez-le pour les voir toutes.
- **Dates** : **Créé** et **Modifié** sont les dates du fichier d’origine au moment de l’import : seul le jour est affiché, sans l’heure. Un tiret les remplace pour les éléments importés avant Pigoune 4.0, ou quand le système de fichiers ne connaît pas la date de création.
- **Tri** : cliquez sur le titre d’une colonne, sauf la vignette, pour trier selon cette colonne, et cliquez de nouveau pour inverser l’ordre. Le bouton de tri fait la même chose. Les éléments sans tag, sans collection ou sans date viennent toujours en dernier, et le tri par favori place les favoris en premier.
- **Taille des vignettes et hauteur des lignes** : **Taille des vignettes** et **Densité des lignes** se règlent dans les [Préférences](#affichage). <kbd>Ctrl</kbd>+<kbd>+</kbd> et <kbd>Ctrl</kbd>+<kbd>-</kbd>, ou la molette de la souris avec <kbd>Ctrl</kbd> enfoncée, passent d’une taille de vignette à l’autre.
- **Les lignes se comportent comme les vignettes** : sélectionnez avec <kbd>Ctrl</kbd>+clic, <kbd>Maj</kbd>+clic ou <kbd>Ctrl</kbd>+<kbd>A</kbd>, ouvrez l’aperçu avec <kbd>Espace</kbd> ou un double-clic, renommez avec <kbd>F2</kbd>, utilisez le même menu du clic droit, et faites glisser des lignes hors de Pigoune ou sur une collection de la barre latérale. Les images animées s’animent au survol d’une ligne.
- **Pied de page** : une ligne sous la liste donne le nombre et le poids total des éléments affichés, et de ceux qui sont sélectionnés. Désactivez-le avec **Afficher le pied de page de la liste** dans les **Préférences**.
- **Clavier** : <kbd>Maj</kbd>+<kbd>Tab</kbd> passe des lignes aux titres de colonnes. Les flèches passent d’un titre à l’autre, <kbd>Entrée</kbd> trie, <kbd>Menu</kbd> ou <kbd>Maj</kbd>+<kbd>F10</kbd> ouvre le menu des colonnes et <kbd>Tab</kbd> revient aux lignes.

### L’aperçu détaillé

Appuyez sur <kbd>Espace</kbd> ou double-cliquez sur un élément pour ouvrir l’aperçu détaillé. Le double-clic ouvre l’application par défaut si vous avez activé ce réglage dans les **Préférences**. Appuyez sur <kbd>Espace</kbd> ou <kbd>Échap</kbd> pour revenir.

<img src="../../data/screenshots/03.png" alt="L’aperçu détaillé d’une illustration de fusée, avec une bande de vignettes en bas" width="720">

#### Zoomer et déplacer

| Pour… | Faites ceci |
|---|---|
| **Zoomer** | Utilisez la molette, un pincement à deux doigts, ou <kbd>+</kbd> et <kbd>-</kbd>. |
| **Alterner entre la taille réelle et l’image ajustée** | Double-cliquez sur l’image. |
| **Ajuster à la fenêtre** | Appuyez sur <kbd>0</kbd>. |
| **Voir la taille réelle** | Appuyez sur <kbd>1</kbd>. |
| **Déplacer une image zoomée** | Faites-la glisser pour en examiner n’importe quelle partie, ou utilisez <kbd>Maj</kbd> et les flèches. |
| **Changer le fond** | Utilisez le bouton **Fond** de la barre du haut. Vous pouvez aussi donner un raccourci à **Fond suivant derrière les images** dans les préférences ; hors de l’aperçu, il change le fond des vignettes. |

#### Passer d’un élément à l’autre

- Utilisez les flèches du clavier, les boutons fléchés qui apparaissent quand vous bougez la souris, ou un balayage à deux doigts. <kbd>Début</kbd> et <kbd>Fin</kbd> mènent au premier et au dernier élément.
- Une bande de vignettes en bas montre les éléments voisins : cliquez sur l’une d’elles pour l’afficher. Elle est masquée en plein écran et dans les fenêtres étroites. Désactivez-la avec **Afficher la bande de vignettes** dans le menu du zoom.
- Appuyez sur <kbd>F11</kbd>, ou choisissez **Plein écran** dans le menu du zoom, pour occuper tout l’écran. La barre du haut revient quand vous bougez la souris ou appuyez sur <kbd>Tab</kbd>, et <kbd>Échap</kbd> quitte le plein écran.
- Quand vous parcourez plusieurs images sélectionnées de mêmes dimensions, le zoom et l’endroit regardé sont gardés de l’une à l’autre, pour comparer le même détail.

#### Agir sur l’élément

- Les boutons **Ouvrir avec…**, **Copier** et **Exporter vers…** de la barre du haut agissent sur l’élément affiché.
- **Afficher les détails** ouvre le panneau de détails à côté de l’élément, pour le taguer, le ranger ou lui ajouter une note sans quitter l’aperçu. Pigoune retient s’il est ouvert.
- L’étoile à côté du bouton de retour ajoute l’élément à vos favoris.
- <kbd>Suppr</kbd> envoie l’élément à la corbeille, et l’aperçu passe au suivant.

Un clic droit sur l’image propose **Ouvrir avec…**, **Afficher dans Fichiers**, **Annoter…**, **Copier**, **Exporter vers…**, **Convertir et exporter…**, **Cadrer et définir comme fond d’écran…**, **Ajouter aux favoris**, **Ajouter à une collection…** et **Mettre à la corbeille**.

#### Vérifier icônes et pixels

- Un contour en pointillés montre les vrais bords de l’image, marges transparentes comprises. Désactivez-le avec **Afficher les limites de l’image** dans le menu du zoom.
- À partir de 800 %, une grille légère sépare les pixels des images, pratique pour vérifier une icône ou du pixel art. Désactivez-la avec **Afficher la grille des pixels** dans le menu du zoom.
- Pour un fichier ICO qui contient plusieurs tailles, des boutons sous l’image affichent chaque taille telle qu’elle a été dessinée (16, 32, 48, 256…).

#### Animations

Pour une animation, une barre sous l’image la met en pause, la relance et la parcourt image par image, en indiquant laquelle est affichée.

Au clavier, <kbd>K</kbd> met en pause ou relance, et <kbd>,</kbd> et <kbd>.</kbd> affichent l’image précédente et suivante.

*Voir aussi : [Réutiliser vos éléments](#réutiliser-vos-éléments), [Raccourcis clavier](#raccourcis-clavier).* · [Retour au sommaire](#sommaire)

## Réutiliser vos éléments

Sortez vos éléments de Pigoune, ou transformez-les : une copie, un export, un fond d’écran.

### En un coup d’œil

| Je veux… | Comment | Détails |
|---|---|---|
| Utiliser un élément dans une autre application | Le glisser depuis la grille | [Glisser et copier](#glisser-et-copier) |
| Copier un élément | <kbd>Ctrl</kbd>+<kbd>C</kbd>, puis coller | [Glisser et copier](#glisser-et-copier) |
| Enregistrer des éléments dans un dossier | **Exporter vers…** | [Exporter vers un dossier](#exporter-vers-un-dossier) |
| Enregistrer une collection en dossiers | **Exporter la collection…**, dans le menu du clic droit de la collection | [Exporter vers un dossier](#exporter-vers-un-dossier) |
| Enregistrer toute la bibliothèque en dossiers | **Gérer la bibliothèque**, onglet **Export** | [Exporter vers un dossier](#exporter-vers-un-dossier) |
| Changer le format ou la taille | **Convertir et exporter…** | [Convertir et exporter](#convertir-et-exporter) |
| Modifier un élément dans une autre application | **Ouvrir avec…** | [Ouvrir et localiser](#ouvrir-et-localiser) |
| Ajouter la version suivante d’un fichier | **Ajouter une nouvelle version…** | [Ajouter une nouvelle version](#ajouter-une-nouvelle-version) |
| Voir le fichier sur le disque | **Afficher dans Fichiers** | [Ouvrir et localiser](#ouvrir-et-localiser) |
| Trouver ce qui se ressemble | **Trouver des éléments similaires…** | [Trouver des éléments similaires](#trouver-des-éléments-similaires) |
| Faire un fond d’écran | **Cadrer et définir comme fond d’écran…** | [Fonds d’écran](#fonds-décran) |

Hormis le glisser-déposer et l’export d’une collection ou de toute la bibliothèque, ces actions sont dans le menu du clic droit d’un élément.

### Glisser et copier

Glissez des éléments depuis la grille vers n’importe quelle application : un éditeur de texte, un logiciel de graphisme, une page web… Pigoune y dépose une copie qui porte le nom de l’élément.

Avec beaucoup d’éléments lourds, ou sur un disque lent, le pointeur peut montrer que Pigoune prépare les copies : gardez le bouton appuyé jusqu’à ce qu’il change, puis déposez.

Vous pouvez aussi copier des éléments : appuyez sur <kbd>Ctrl</kbd>+<kbd>C</kbd>, puis collez-les dans l’autre application. Un petit dessin SVG est copié comme une image d’au moins 512 pixels, pour rester net.

<details>
<summary>Si un pointeur de déplacement apparaît</summary>

Certaines applications, comme Fichiers, peuvent afficher un pointeur de déplacement. C’est la copie déposée qui est déplacée, jamais l’élément de votre bibliothèque.

</details>

### Exporter vers un dossier

Choisissez **Exporter vers…** dans le menu du clic droit, puis un dossier. Les fichiers existants ne sont jamais écrasés. Une fenêtre montre l’avancement et permet d’annuler ; les fichiers déjà copiés restent dans le dossier.

Pour exporter une seule collection, faites un clic droit dessus dans la barre latérale et choisissez **Exporter la collection…**. Pigoune crée un dossier à son nom, avec un sous-dossier par sous-collection, et y place les fichiers d’origine, selon les mêmes règles que pour toute la bibliothèque.

Pour exporter toute la bibliothèque en dossiers ordinaires, utilisez l’onglet **Export** de **Gérer la bibliothèque** (voir [Exporter toute la bibliothèque](#exporter-toute-la-bibliothèque)).

### Convertir et exporter

Changez le format et la taille pendant l’export. Choisissez **Convertir et exporter…** dans le menu du clic droit, puis :

1. Choisissez PNG, JPEG, WebP, AVIF ou ICO.
2. Réglez les options ci-dessous.
3. Choisissez un dossier.

<img src="../../data/screenshots/04.png" alt="La fenêtre Convertir et exporter réglée sur le format ICO, avec les tailles à inclure" width="720">

#### Options de format

| Option | Effet |
|---|---|
| **Qualité** | JPEG et AVIF proposent un réglage de qualité. |
| **Fond** | Une couleur de fond remplit les zones transparentes. Le JPEG en utilise toujours une, car il n’a pas de transparence. |
| **Tailles de l’icône** | Cochez les tailles à inclure (16, 32, 48 et 256 par défaut). Elles vont toutes dans un seul fichier d’icône. Les tailles plus grandes qu’une image en pixels sont ignorées. |
| **Plusieurs tailles** | Pour le PNG seulement. Donne un fichier pour chaque taille cochée, par exemple `logo-32x32.png` et `logo-256x256.png`. La taille est celle du plus grand côté, et les tailles plus grandes qu’une image en pixels sont ignorées. |

Les autres formats gardent la transparence, sauf si vous désactivez **Garder la transparence** pour utiliser aussi une couleur de fond.

#### Options de taille

| Option | Effet |
|---|---|
| **Largeur et hauteur** | En pixels ou en pourcentage. 100 % garde la taille d’origine. |
| **Garder les proportions** (le cadenas) | Cadenas fermé, les proportions sont gardées : changer un côté ajuste l’autre. Ouvrez-le pour étirer librement une image. |
| **Ne pas agrandir les petites images** | Proposé quand vous exportez plusieurs images avec une taille en pixels. Une image plus petite que cette taille garde la sienne au lieu d’être agrandie. Les SVG prennent toujours la taille demandée. Cette option est activée à chaque ouverture de la fenêtre : désactivez-la pour agrandir aussi les petites images. |
| **Taille de mon écran** | Adapte plusieurs images à votre écran d’un coup : chaque image prend exactement la taille de l’écran où se trouve Pigoune, par exemple 1920 × 1080. |
| **Remplir l’écran** | Centre l’image, couvre tout l’écran et coupe ce qui dépasse. |
| **Image entière** | Garde toute l’image et remplit les bandes avec la couleur de fond, ou les laisse transparentes quand la transparence est gardée. |

Cadenas fermé, chaque image garde ses proportions. Quand vous exportez plusieurs images avec une taille en pixels, leur côté le plus long prend la même taille pour toutes, même si elles n’ont pas la même forme, sauf les petites, qui gardent leur taille tant que **Ne pas agrandir les petites images** est activé. La taille affichée au départ est celle de la première image : pour garder la taille de chacune, choisissez **%** et 100. En pourcentage, chaque image est redimensionnée à partir de sa propre taille.

<details>
<summary>À savoir</summary>

- Un SVG reste net à toutes les tailles ; une image en pixels agrandie devient floue.
- Un fichier redimensionné porte sa taille dans son nom, par exemple `logo-512x384.png`.
- Depuis l’aperçu, une animation en pause exporte l’image affichée, nommée par exemple `spinner-image-3.png`.
- Pigoune retient votre format, votre qualité, la transparence, votre fond, les tailles de l’icône et votre unité pour le prochain export, mais la taille proposée est toujours celle de l’original.
- L’original reste intact dans la bibliothèque, et les fichiers existants ne sont jamais écrasés.

</details>

### Ouvrir et localiser

| Pour… | Faites ceci |
|---|---|
| **Ouvrir** un élément dans une autre application, un logiciel de retouche par exemple | Choisissez **Ouvrir avec…**. L’application reçoit une copie. |
| **Retrouver le fichier sur le disque** | Choisissez **Afficher dans Fichiers**. Votre gestionnaire de fichiers s’ouvre sur le fichier stocké dans la bibliothèque. Pour une image annotée, il s’ouvre sur une copie de l’image annotée. |
| **Retrouver l’original intact** d’une image annotée | Choisissez **Afficher l’original**. Votre gestionnaire de fichiers s’ouvre sur l’original stocké dans la bibliothèque. |

Votre bibliothèque reste intacte : l’autre application travaille sur une copie temporaire. Pour garder vos modifications, enregistrez-les **dans un autre dossier**, Images par exemple, puis importez ce fichier. Si vous enregistrez par mégarde dans la copie temporaire, Pigoune ne l’efface pas, mais elle n’apparaît pas dans votre bibliothèque.

> [!WARNING]
> Le fichier montré par **Afficher l’original**, et par **Afficher dans Fichiers** pour une image non annotée, est le vrai fichier. Ne le déplacez pas, ne le renommez pas et ne le modifiez pas à cet endroit : la vérification de l’onglet **Santé** le signalerait. La copie d’une image annotée que montre **Afficher dans Fichiers** n’est qu’une copie : Pigoune ne l’utilise pas.

### Ajouter une nouvelle version

Un logo vous revient corrigé ? Choisissez **Ajouter une nouvelle version…** dans le menu du clic droit de l’ancien, puis le nouveau fichier. Il devient un élément à part entière, avec les tags, les collections, l’auteur, la licence et la source de l’ancien. La note, l’étoile des favoris et les annotations ne sont pas recopiées, et l’ancienne version ne change pas.

Si les deux fichiers ont le même nom, le nouvel élément s’appelle `logo (2)`. Si le fichier est déjà dans la bibliothèque, aucune copie n’est ajoutée et un message nomme l’élément qui le contient. Si cet élément était à la corbeille, il en sort.

### Trouver des éléments similaires

Choisissez **Trouver des éléments similaires…** dans le menu du clic droit d’un seul élément. Une fenêtre liste ceux qui lui ressemblent, du plus proche au plus éloigné, même dans un autre format ou une autre taille.

Chacun est marqué **Presque identique**, **Très proche** ou **Ressemblant**. Pour une même mention, ceux dont les couleurs sont les plus proches passent en premier. Cliquez sur un élément pour l’afficher dans **Tout**.

> [!NOTE]
> Si l’élément n’a pas encore été analysé, ou si son image est trop simple pour être comparée (une seule couleur, ou rien de visible), la fenêtre le dit.

### Fonds d’écran

Cadrez n’importe quelle image et faites-en votre fond d’écran. Choisissez **Cadrer et définir comme fond d’écran…** dans le menu du clic droit de la grille ou de l’aperçu.

#### Cadrer l’image

Une grande fenêtre montre un écran virtuel à la résolution réelle de l’écran où se trouve Pigoune, par exemple 1920 × 1080, avec l’image cadrée comme GNOME le ferait.

| Pour… | Faites ceci |
|---|---|
| **Déplacer** l’image | Faites-la glisser. |
| **Zoomer** | Utilisez la molette, le curseur, ou <kbd>+</kbd> et <kbd>-</kbd>. |
| **Ajuster** | Utilisez les flèches (<kbd>Maj</kbd> pour aller plus loin). |

Trois boutons règlent le cadrage :

| Bouton | Effet |
|---|---|
| **Remplir** | Revient au cadrage de GNOME. |
| **Entière** | Montre toute l’image. |
| **100 %** | Montre un pixel de l’image par pixel de l’écran. |

<img src="../../data/screenshots/09.png" alt="La fenêtre de cadrage du fond d’écran : un écran virtuel avec une image en portrait sur un fond flouté, et ses réglages" width="720">

#### Aides au cadrage

| Option | Effet |
|---|---|
| **Miroir** | Retourne l’image de gauche à droite, dans le fond d’écran seulement. |
| **Règle des tiers** | Affiche des lignes qui divisent l’écran en tiers, pour vous aider à placer le sujet. |
| **Magnétisme** | Actif au départ : l’image que vous déplacez s’accroche au centre et aux bords de l’écran, et une ligne bleue montre où. |

Ce qui dépasse de l’écran reste visible, estompé. Quand l’image est agrandie au-delà de 100 %, un message sur l’écran virtuel prévient qu’elle sera floue.

Le bouton plein écran, ou <kbd>F11</kbd>, montre l’écran virtuel en vraie grandeur. Un court message rappelle qu’il s’agit d’une simulation. Appuyez sur <kbd>Échap</kbd> pour revenir.

#### Image et écrans

| Option | Effet |
|---|---|
| **Assombrir** (sous **Image**) | Assombrit tout le fond d’écran, jusqu’à 60 %, pour que les icônes et les barres restent lisibles. |
| **Préparer pour** | Avec plusieurs écrans, choisit celui pour lequel le fond d’écran est généré. GNOME affiche le même fond d’écran sur tous les écrans et l’adapte aux autres. |
| **Simulation du bureau** | Dessine une imitation des barres de votre bureau sur l’écran virtuel. Désactivez-la pour voir l’image seule. |

Comme **Miroir**, **Assombrir** ne change que le fond d’écran, jamais l’élément.

La simulation imite GNOME, KDE Plasma, Cinnamon, Xfce, MATE, COSMIC ou Budgie, celui que vous utilisez étant choisi d’office.

#### Espace vide

Sous **Espace vide**, choisissez ce qui remplit l’écran autour d’une image plus petite.

| Choix | Ce qu’il fait |
|---|---|
| **Couleur** | Noire au départ. Choisissez l’une des couleurs principales de l’image, le noir ou le blanc. |
| **Dégradé** | Part des deux couleurs principales de l’image, du haut vers le bas. |
| **Flou** | La même image, agrandie et floutée derrière elle. |
| **Mosaïque** | L’image répétée sur tout l’écran, pratique pour les motifs. |

La pastille arc-en-ciel ouvre le sélecteur de couleur de GNOME.

Un dégradé a trois réglages de plus :

| Réglage | Effet |
|---|---|
| **Angle** | Fait tourner le dégradé (0° vers le haut, 90° vers la droite, 180° vers le bas). |
| **Couleur de début** et **Couleur de fin** | Ouvrent le sélecteur de couleur de GNOME. |
| **Inverser les couleurs** | Échange les deux couleurs. |

#### Définir le fond d’écran

**Définir comme fond d’écran** crée une image à la taille de l’écran : le bureau montre ce que vous avez cadré. Une petite fenêtre montre la préparation, puis GNOME vous demande de confirmer.

Cochez **Ajouter aussi à la bibliothèque la version modifiée** pour garder cette image comme nouvel élément. Elle est ajoutée une fois le fond d’écran appliqué : si vous annulez quand GNOME vous demande de confirmer, rien n’est ajouté.

*Voir aussi : [Capturer et annoter](#capturer-et-annoter), [Votre bibliothèque](#votre-bibliothèque).* · [Retour au sommaire](#sommaire)

## Capturer et annoter

Faites une capture d’écran, collez une image ou ouvrez-en une de votre bibliothèque, puis annotez-la avec des formes, du texte, des flèches, du flou et plus encore.

L’éditeur s’ouvre dans la fenêtre d’une bibliothèque ouverte : il y a donc toujours un endroit où garder le résultat.

> [!NOTE]
> Les annotations ne modifient jamais le fichier d’origine. Elles sont conservées à côté, et vous pouvez les modifier plus tard.

<img src="../../data/screenshots/12.png" alt="L’éditeur d’annotation sur une capture d’écran, avec un rectangle au tracé esquissé, une flèche, un texte, une étape numérotée, une bulle et une adresse e-mail floutée" width="720">

### Commencer une capture

Une image à annoter (capture, image collée ou image de la bibliothèque) peut mesurer jusqu’à 8000 pixels de côté.

#### Faire une capture d’écran

Choisissez **Faire une capture d’écran** dans le menu d’importation, appuyez sur <kbd>Ctrl</kbd>+<kbd>Maj</kbd>+<kbd>S</kbd>, ou utilisez l’action **Faire une capture d’écran** de l’icône de Pigoune (clic droit dessus dans votre lanceur).

Pigoune cache sa fenêtre, et votre bureau vous demande de choisir la zone, une fenêtre ou tout l’écran.

Votre bureau enregistre aussi sa propre copie de la capture, en général dans **Images** ou dans son dossier **Captures d’écran**. Pour éviter ce doublon, activez **Préférences › Comportement › Garder les captures d’écran uniquement dans Pigoune** : cette copie est supprimée définitivement, sans passer par la corbeille, une fois que Pigoune a reçu la capture. Cela concerne uniquement les captures que vous faites avec Pigoune : celles que vous faites avec votre bureau ou une autre application ne sont jamais touchées. Avec le Flatpak, Pigoune vous demande d’abord de choisir le dossier où votre bureau enregistre ses captures, car il n’a pas le droit d’y supprimer quoi que ce soit sans votre accord.

Pigoune ne supprime que le fichier exact que votre bureau vient d’enregistrer pour lui, après avoir vérifié son emplacement, sa date et son contenu. Au moindre doute, la copie reste à sa place et Pigoune vous le dit. Les captures que vous faites sans Pigoune, et tous vos autres fichiers, ne sont jamais touchés.

Quand la copie reste, Pigoune vous dit pourquoi :

- **Elle est dans un autre dossier** : Pigoune vous donne son nom pour que vous puissiez le choisir dans les préférences.
- **Le dossier choisi est en lecture seule pour Pigoune** : choisissez-le à nouveau dans les préférences, sans l’option de lecture seule du sélecteur de dossier.
- **Votre système n’indique pas où est la copie** : cela arrive avec le Flatpak sur un système plus ancien, comme Ubuntu 24.04. La copie y reste toujours.
- **Le disque ne permet pas une suppression sûre** : certains disques, souvent externes, ne pourraient pas rendre le fichier si une dernière vérification échouait, donc Pigoune n’y touche pas.
- **La copie n’a pas pu être identifiée avec certitude** : par exemple, elle a été modifiée depuis la capture.

Quand ce réglage est activé, une capture que vous quittez sans l’enregistrer n’est gardée nulle part. Si votre ordinateur s’arrête au moment précis de la suppression, la copie peut se retrouver à côté de sa place habituelle, dans un dossier nommé « Pigoune » suivi de lettres et de chiffres.

#### Coller une image

Copiez une image n’importe où, puis choisissez **Coller et annoter** dans le menu d’importation ou appuyez sur <kbd>Ctrl</kbd>+<kbd>Maj</kbd>+<kbd>V</kbd>.

#### Annoter une image de votre bibliothèque

Sélectionnez l’image et choisissez **Annoter…** dans le panneau de détails ou le menu du clic droit, ou appuyez sur <kbd>Ctrl</kbd>+<kbd>E</kbd>. Les images animées ne peuvent pas être annotées.

#### Partir d’un raccourci de votre bureau

Associez la commande `pigoune --capture` (ou la commande Flatpak complète ci-dessous) à une touche dans les réglages de votre bureau :

```sh
flatpak run io.github.gor3pig.Pigoune --capture
```

Si Pigoune n’est pas lancé, il démarre, rouvre votre dernière bibliothèque et fait la capture.

### Annoter

Les outils sont dans le panneau de l’éditeur, à droite (dans une fenêtre étroite, dans le panneau qui monte du bas). Chaque outil a une lettre qui le sélectionne, indiquée dans son infobulle.

| Outil | Touche | Ce qu’il fait |
|---|---|---|
| Sélection | <kbd>V</kbd> | Sélectionner, déplacer et redimensionner une annotation |
| Rogner | <kbd>C</kbd> | Ne garder qu’une partie de l’image |
| Rectangle, Ellipse | <kbd>R</kbd>, <kbd>O</kbd> | Formes, pleines ou en simple contour ; un rectangle peut avoir des coins arrondis |
| Ligne, Flèche | <kbd>L</kbd>, <kbd>A</kbd> | Une ligne droite, ou une flèche qui peut être courbe, avec plusieurs formes de pointe au choix |
| Texte | <kbd>T</kbd> | Ajouter du texte : cliquez, tapez, puis cliquez ailleurs ou appuyez sur <kbd>Échap</kbd> ou <kbd>Ctrl</kbd>+<kbd>Entrée</kbd> pour terminer. Pendant la correction d’un texte déjà posé, <kbd>Échap</kbd> rend l’ancien |
| Bulle | <kbd>U</kbd> | Une bulle de BD, de parole ou de pensée, avec une pointe déplaçable et un texte centré |
| Étapes | <kbd>N</kbd> | Pastilles numérotées (ou lettrées) qui se renumérotent seules. **Numéro** commence à un autre numéro, pour un tutoriel en plusieurs images, et les suivantes continuent |
| Crayon, Surligneur | <kbd>P</kbd>, <kbd>H</kbd> | Traits à main levée, lissés |
| Flou, Pixelisation | <kbd>B</kbd>, <kbd>X</kbd> | Cacher une information privée : l’effet s’applique à tout ce qui est dessiné en dessous. **Pixelisation** peut aussi la couvrir d’une couleur unie |
| Projecteur | <kbd>S</kbd> | Assombrir tout sauf un rectangle, un rectangle arrondi ou un ovale |
| Image | <kbd>I</kbd> | Poser une autre image de votre bibliothèque, comme un logo ou une icône, sur celle-ci |
| Habillage | <kbd>D</kbd> | Entourer l’image d’un fond, d’une marge, de coins arrondis et d’une ombre |

<kbd>Suppr</kbd> supprime l’annotation sélectionnée. Pour en choisir plusieurs avec l’outil **Sélection**, maintenez <kbd>Ctrl</kbd> et cliquez sur chacune, dans l’image ou dans les calques, ou appuyez sur <kbd>Ctrl</kbd>+<kbd>A</kbd> pour les choisir toutes. Celles qui sont masquées ou verrouillées sont laissées de côté. Vous pouvez ensuite les déplacer, les dupliquer, les copier ou les supprimer ensemble, ou leur donner la même couleur, et une seule annulation remet tout en place. <kbd>Échap</kbd> les désélectionne.

**Rogner** fonctionne avec des proportions libres ou fixes : tracez le cadre directement sur l’image, ou tirez ses bords, puis cliquez sur **Appliquer** ou appuyez sur <kbd>Entrée</kbd> pour rogner, sur **Annuler** ou <kbd>Échap</kbd> pour renoncer. Choisir un autre outil abandonne aussi un cadre non appliqué, alors qu’enregistrer, copier ou exporter l’applique. **Réinitialiser** revient à l’image entière : passez par là pour tracer un nouveau cadre sur une image déjà rognée.

#### Poser une image

**Image** ouvre votre bibliothèque : choisissez un logo, une icône ou n’importe quelle image fixe, et elle apparaît au milieu, prête à être déplacée. Tirez un coin pour changer sa taille, toujours en gardant ses proportions, et la poignée ronde pour la tourner. Ses réglages sont l’opacité, la rotation et l’ombre, qui ne sont pas gardés pour la prochaine image posée. Les zones transparentes restent transparentes.

Pigoune garde une copie réduite avec vos annotations : rien ne change si vous modifiez ou supprimez plus tard l’image posée.

#### Les réglages d’un outil

Chaque outil de dessin garde les derniers réglages utilisés, d’une image à l’autre, même après la fermeture de Pigoune : couleur (l’une des huit, n’importe quelle autre avec le bouton multicolore, ou une couleur de l’image avec la pipette, qui lit aussi l’habillage), opacité, épaisseur, ombre et d’autres réglages. Si vous changez un réglage pendant qu’une annotation est sélectionnée, il s’applique à cette annotation, puis à la prochaine que vous dessinez avec le même outil. La rotation, la courbure d’une flèche et la force d’un flou ou d’une pixelisation restent propres à leur annotation, et une nouvelle image ne commence jamais avec un flou ou une pixelisation plus faible que d’habitude. Sur une image dont le petit côté dépasse 1080 pixels, les traits, les textes et les pastilles d’étape commencent plus gros pour rester lisibles, tant que vous n’avez pas choisi leur taille vous-même. Quand un outil est choisi et qu’aucune annotation n’est sélectionnée, **Réinitialiser** rétablit ses réglages d’origine. L’outil Texte a aussi la police, la taille, le gras, l’italique, le fond, la bulle et le contour.

- **Type de trait** choisit un trait continu, en tirets ou pointillé, pour les rectangles, ellipses, lignes, bulles, le crayon et les flèches à tige régulière.
- **Aspect du tracé** (Précis, Esquissé ou Très esquissé) donne aux rectangles, ellipses, lignes, flèches et bulles l’allure d’un dessin fait à la main. Rectangles, ellipses, lignes et bulles sont tracés comme au feutre : un trait qui s’épaissit et s’affine, avec un second plus fin quand le trait est continu ; une flèche tremble seulement un peu.
- La valeur d’un curseur est écrite à côté de son nom, par exemple **Opacité 98 %**.
- Une forme garde le même tracé à chaque ouverture, et sa copie est identique à l’original.
- Les flèches peuvent être régulières ou effilées. Une flèche avec une pointe aux deux extrémités est toujours régulière.
- Un réglage qui ne changerait rien n’est pas affiché : par exemple, **Taille de la pointe** disparaît quand la flèche n’a pas de pointe.

#### Habiller l’image

Une nouvelle image s’ouvre sans habillage, et une image enregistrée avec un habillage s’ouvre avec lui. Choisissez **Habillage**, ou cliquez sur sa ligne en bas du panneau **Calques**, pour en ajouter un avec les derniers réglages utilisés, que Pigoune retient même après sa fermeture (sauf les images : une image de fond ou une seconde capture reste propre à son image). L’image se met à jour pendant que vous changez ces réglages :

<img src="../../data/screenshots/17.png" alt="Deux captures dans des cadres de fenêtre, en éventail sur un fond bleu et violet, avec une flèche qui va de l’une à l’autre, deux étapes numérotées, une adresse floutée et une légende dans la marge" width="720">

- **Styles** : **Sobre**, **Tutoriel** et **Annonce** règlent tout d’un coup. Le bouton **+** enregistre les réglages du moment sous le nom de votre choix, jusqu’à 12 styles, et la croix à côté de ce nom supprime le style. Quand le fond suit les couleurs de l’image, **Garder ce fond, quelles que soient les couleurs de l’image** l’enregistre tel quel. **Surprends-moi** essaie une autre allure ; **Annuler** rend la précédente.
- **Fond** : **Assorti** propose six dégradés tirés des couleurs de votre image, **Image** utilise une image de votre bibliothèque, **Couleur** propose des couleurs unies ou un fond transparent, et **Flou** reprend votre image, agrandie et floutée, sans les annotations que vous y avez ajoutées. Ce que vous avez masqué avec **Flou** ou **Pixelisation** reste masqué, mais une forme pleine est laissée de côté comme les autres annotations : si vous vous en êtes servi pour cacher quelque chose, choisissez un autre fond.
- **Cadre** ouvre un menu de 33 cadres avec leur aperçu : **Fenêtres** (fenêtre, navigateur, éditeur de code, lecteur vidéo…), **Appareils** (ordinateur portable, tablette, téléphone, télévision rétro, console de poche…), **Papier et objets** (photo instantanée, carnet, tableau de liège, ardoise…) et **Effets** (verre, pile de cartes, néon, bande dessinée…). Une coche marque celui qui est choisi. Le menu reste ouvert pendant que vous essayez ; au clavier, les flèches passent d’un cadre à l’autre et <kbd>Tab</kbd> ferme le menu et passe au réglage suivant. Le cadre se place autour de l’image et ne la recouvre pas ; la tablette, le téléphone et la télévision arrondissent seulement ses coins. La console place ses boutons sur les côtés d’une image large et sous une image haute.
- **Marge**, **Coins arrondis** et **Ombre** suivent la taille de l’image : une petite et une grande capture ont ainsi la même allure. Certains cadres, comme le téléphone ou le timbre, fixent eux-mêmes les coins : **Coins arrondis** est alors grisé.
- **Captures** montre une seconde image de votre bibliothèque avec la vôtre, **Côte à côte** ou en **Éventail**. Elle prend la forme de la vôtre : ce qui dépasse à droite ou en bas n’est pas montré. Le tout se comporte comme une seule image : les annotations se posent partout, droites à l’écran, même sur les images penchées d’un éventail. Seul l’outil **Rogner** montre votre image seule et à plat, car il ne coupe qu’elle. Sur une très grande image, **Captures** est grisé.
- **Format** ajoute du fond autour de l’image pour la rendre carrée, en 16:9 ou en bannière. L’image elle-même n’est jamais coupée.
- **Taille finale** donne la taille de l’image enregistrée, marge comprise.
- Les annotations peuvent déborder sur la marge, le cadre et la seconde capture : glissez-en une dessus, ou dessinez-la directement là. Seul ce qui dépasse du bord de l’image finale est coupé. **Flou** et **Pixelisation** s’y posent aussi et cachent tout ce qui est dessous, mais seulement ce qu’ils recouvrent : vérifiez que rien de privé ne reste à côté. Sur un fond transparent, ce qu’ils recouvrent dans la marge devient blanc. **Projecteur** éclaire l’endroit de votre choix et assombrit tout le reste de l’image finale, fond et cadre compris ; les endroits vides d’un fond transparent restent vides. Une annotation qu’un rognage a laissée dehors est coupée au bord de l’image, jusqu’à ce que vous la déplaciez seule ou sur la seconde capture.
- Quand vous changez la disposition, la marge, le cadre, le format ou le rognage, chaque annotation reste sur l’image qui est sous son centre et se penche avec elle dans un éventail. Une ligne ou une flèche garde chaque bout sur son image, et ce que vous posez sur la seconde capture grandit ou rapetisse avec elle. Une légende sur le cadre ou dans la marge garde sa distance au bord. Vous pouvez toujours la déplacer, la tourner et la régler librement, et un seul **Annuler** remet tout en place. Si la seconde capture s’en va, ses annotations restent où elles sont (un rognage élargi peut alors les faire apparaître sur votre image) et retrouvent leur place avec elle, sauf si vous les avez déplacées. Un **Flou** ou une **Pixelisation** posés sur une image ajoutée avec l’outil **Image** la suivent, et ce qu’ils cachent entièrement les suit. Un **Flou** posé à cheval sur les deux images suit celle qui est sous son centre : vérifiez qu’il couvre toujours l’autre.
- L’œil de la ligne **Habillage** masque l’habillage sans perdre ses réglages, et **Retirer l’habillage** l’enlève. Les deux peuvent être annulés.

Avec **Image** ou une seconde capture, Pigoune garde une copie réduite de l’image choisie avec la vôtre, y compris dans les sauvegardes : le résultat reste le même si vous supprimez cette image de la bibliothèque.

Vous pouvez toujours annoter, rogner ou déplacer une annotation : cliquez dessus dans l’image pour revenir à l’outil **Sélection**.

#### Les bulles de BD

- Glissez pour dessiner la bulle, puis tapez : le texte est centré et passe à la ligne tout seul. Double-cliquez sur une bulle pour modifier son texte.
- **Forme de la bulle** choisit un ovale, un rectangle arrondi ou un nuage pour une pensée, et **Bosses du nuage** règle la taille des bosses du nuage.
- Glissez la poignée ronde au bout de la pointe pour la diriger où vous voulez. Elle peut s’éloigner au plus d’une largeur de bulle sur les côtés, ou d’une hauteur de bulle vers le haut ou le bas.
- **Police de la bulle** choisit une police de BD ou la police normale, et **Fond de la bulle** la couleur de l’intérieur.
- Activez **Ombre** et choisissez-la douce ou dure avec **Style d’ombre**. Un **Type de trait** en tirets fait un murmure.

#### Dessiner avec précision

- Maintenez <kbd>Maj</kbd> en dessinant pour des lignes droites à des multiples de 45 degrés, et des carrés et des cercles parfaits.
- Maintenez <kbd>Maj</kbd> avant de commencer un trait de **Crayon** ou de **Surligneur** pour le tracer parfaitement droit.
- Maintenez <kbd>Maj</kbd> en déplaçant une annotation pour la garder sur une même ligne, ou en tirant un coin pour garder ses proportions.
- Maintenez <kbd>Alt</kbd> en déplaçant pour désactiver les guides qui alignent une annotation sur l’image, sur l’habillage et sur les autres annotations.
- <kbd>+</kbd> et <kbd>-</kbd> zooment, <kbd>0</kbd> ajuste l’image à la fenêtre et <kbd>1</kbd> l’affiche à sa taille réelle, comme dans l’aperçu. La molette zoome aussi, et glisser avec le bouton du milieu déplace une image zoomée quel que soit l’outil.
- Annuler et rétablir fonctionnent comme partout : <kbd>Ctrl</kbd>+<kbd>Z</kbd> et <kbd>Ctrl</kbd>+<kbd>Maj</kbd>+<kbd>Z</kbd>.

#### Sélectionner et modifier

Une nouvelle annotation reste sélectionnée : vous pouvez la déplacer, la redimensionner par ses poignées et changer ses réglages tout de suite, avec l’outil **Sélection**, qui revient après chaque dessin. Pour en dessiner plusieurs de suite, double-cliquez sur l’outil de dessin ou appuyez deux fois sur sa lettre.

- Un outil de dessin dessine toujours, même par-dessus une autre annotation. Pour sélectionner une annotation, prenez l’outil **Sélection**, ou maintenez <kbd>Ctrl</kbd> avec un outil de dessin.
- Une forme vide se sélectionne par son contour. Une fois sélectionnée, elle se déplace aussi par son intérieur.
- Une flèche sélectionnée a une poignée ronde au milieu : tirez-la pour courber la flèche, double-cliquez dessus pour la redresser.
- Une bulle sélectionnée a une poignée ronde au bout de sa pointe.
- Pour déplacer un flou, une pixelisation ou un projecteur, tirez-le par son intérieur avec l’outil **Sélection**.
- Les flèches du clavier déplacent la sélection d’un pixel (dix avec <kbd>Maj</kbd>).
- <kbd>Ctrl</kbd>+<kbd>Maj</kbd>+<kbd>D</kbd> la duplique.
- <kbd>Ctrl</kbd>+<kbd>C</kbd> la copie et <kbd>Ctrl</kbd>+<kbd>V</kbd> la colle, même sur une autre image.

#### Redimensionner et faire pivoter

- Un **texte** sélectionné a des poignées comme les autres annotations : en tirer une agrandit ou réduit les lettres, et le coin opposé reste en place.
- La poignée ronde au-dessus du cadre d’une annotation sélectionnée la fait **pivoter**. Maintenez <kbd>Maj</kbd> pour pivoter par pas de 15 degrés. Une pastille d’étape ou un projecteur ne pivote pas.
- Un rectangle, une ellipse, une bulle, un texte, une image, un flou et une pixelisation ont aussi un réglage **Rotation** dans le panneau, de -180 à 180 degrés, pour un angle exact.
- Une ligne, une flèche, un trait de crayon ou de surligneur pivote autour du centre de son cadre, sans réglage d’angle.
- Le cadre et les poignées pivotent avec l’annotation, et un clic la sélectionne là où vous la voyez.

### Calques

Chaque annotation est un calque. Le panneau **Calques** les liste de l’avant vers l’arrière.

<img src="../../data/screenshots/13.png" alt="L’éditeur en style sombre, avec une bulle sélectionnée, ses réglages sous Propriétés et le panneau Calques qui liste les annotations" width="720">

| Pour… | Faites ceci |
|---|---|
| **Changer l’ordre** | Utilisez les boutons au-dessus de la liste, ou glissez une ligne par sa poignée ou par son nom. |
| **Masquer ou afficher** | Cliquez sur l’œil d’une ligne. |
| **Verrouiller** | Cliquez sur le cadenas, pour que l’annotation ne soit pas déplacée par erreur. |
| **Renommer** | Double-cliquez sur le nom, cliquez-y de nouveau après une pause sur le calque sélectionné, ou faites un clic droit sur la ligne. |
| **Dupliquer, supprimer** | Utilisez les boutons au-dessus de la liste, ou faites un clic droit sur une ligne. |

<kbd>Ctrl</kbd>+<kbd>]</kbd> et <kbd>Ctrl</kbd>+<kbd>[</kbd> changent aussi l’ordre, avec <kbd>Maj</kbd> pour passer tout devant ou tout derrière. Toutes ces actions sont aussi dans le menu du clic droit, sur une ligne ou sur une annotation de l’image. Sur une ligne, un appui long ou la touche <kbd>Menu</kbd> ouvrent ce même menu.

Un calque masqué disparaît de l’éditeur et du résultat, mais n’est pas supprimé : vous pouvez le réafficher à tout moment.

### Votre espace de travail

**Outils**, **Propriétés** et **Calques** se partagent le panneau de droite, l’un sous l’autre. Dans une fenêtre étroite, ce panneau s’ouvre par le bas, et **Propriétés** et **Calques** deviennent deux onglets. Les outils forment une petite grille d’icônes : survolez-en une pour voir son nom et son raccourci. Glissez la poignée entre **Propriétés** et **Calques** pour donner plus de hauteur à l’un : Pigoune s’en souvient.

Le bouton à côté de **Rétablir** dans l’en-tête, ou <kbd>F9</kbd>, masque tout le panneau de l’éditeur pour laisser plus de place à l’image. **Enregistrer** et les boutons de copie, d’export et de capture passent alors dans l’en-tête.

Pigoune retient si le panneau est masqué ou affiché. Cela ne change ni vos annotations, ni l’outil choisi, ni le zoom.

### Cacher ce qui est privé

Une annotation **Flou** ou **Pixelisation** cache ce qui est dessous, annotations comprises. Comme toute annotation, elle ne détruit rien : le fichier d’origine reste tel qu’il a été importé. Elle est enregistrée avec les autres annotations et reste modifiable : vous pouvez la déplacer, la redimensionner ou la masquer plus tard. Sa force de départ suit la taille de l’image, pour cacher autant sur une grande photo que sur une petite ; augmentez-la si vous devinez encore ce qu’il y a dessous.

> [!WARNING]
> L’image d’origine reste dans votre bibliothèque, avec ce que vous aviez caché. Un flou ou une pixelisation n’est pas une garantie : avec les bons outils, des chiffres ou un texte court peuvent parfois être retrouvés à partir de ce qui reste, surtout si le réglage est léger et le texte gros. Pour un mot de passe ou un numéro de carte, choisissez **Pixelisation** et réglez **Couvrir avec** sur **Couleur unie** : il ne reste rien à retrouver dessous. Ne partagez jamais le fichier d’origine.

Pigoune en tient compte :

- Si un flou ou une pixelisation est masqué (avec l’œil de son calque), certaines informations peuvent redevenir visibles dans le résultat. Pigoune vous avertit quand vous voulez **copier** ou **exporter** une telle image, l’**ouvrir avec une autre application**, en faire votre **fond d’écran**, l’utiliser dans l’**habillage** d’une autre image ou la poser sur une autre. Pour l’image que vous modifiez, il propose aussi de réafficher cet effet d’abord.
- Glisser une telle image hors de Pigoune est refusé tant que vous n’avez pas réaffiché les effets masqués : Pigoune ne propose pas de continuer quand même.
- L’export d’une collection ou de toute la bibliothèque donne chaque original **et** une copie de chaque image annotée : les originaux peuvent donc contenir des choses qui ne sont plus visibles sur les copies annotées. Pigoune vous le rappelle et vous demande de confirmer avant d’exporter : les originaux ne peuvent pas être laissés de côté.
- Ce que vous retirez avec **Rogner** n’est pas effacé non plus : cela reste dans l’original, et un nouveau rognage peut le faire revenir. Partagez une copie ou un export, jamais l’original.
- L’**habillage** d’une image peut en montrer une autre, et l’outil **Image** en pose une autre dessus. Les deux gardent une copie de cette image, telle qu’elle était quand vous l’avez choisie : si vous y floutez quelque chose plus tard, la copie la montre toujours sans ce flou. Choisissez-la de nouveau pour la mettre à jour.
- **Afficher dans Fichiers** ne pose pas cette question : il montre une copie de l’image annotée dans votre gestionnaire de fichiers, où elle peut ensuite être ouverte ou copiée. Vérifiez d’abord les effets masqués si cela compte pour vous.

### Garder le résultat

- **Enregistrer** ajoute l’image annotée à votre bibliothèque sous un nom qui reprend la date, avec le tag `capture`, et l’affiche sélectionnée. Si une collection est ouverte, la capture y est rangée et le message la nomme. Une image déjà présente dans la bibliothèque est refusée, et le message nomme l’élément existant.
- Le menu à côté d’**Enregistrer** copie l’image annotée dans le presse-papiers (<kbd>Ctrl</kbd>+<kbd>Maj</kbd>+<kbd>C</kbd>) ou l’exporte en PNG (<kbd>Ctrl</kbd>+<kbd>Maj</kbd>+<kbd>E</kbd>). Le nom proposé pour le PNG est celui de l’élément suivi de « (annoté) » : l’export ne prend donc jamais le nom de votre original. Une capture pas encore enregistrée est nommée avec sa date et son heure.
- Si vous revenez en arrière sans enregistrer, Pigoune vous demande d’abord quoi faire : enregistrer, abandonner ou rester dans l’éditeur. Il le demande aussi si vous n’avez rien dessiné sur la capture.
- Si Pigoune se ferme pendant que vous annotez une capture, la capture est gardée en brouillon, et Pigoune propose de la reprendre la prochaine fois qu’une bibliothèque s’ouvre. Les annotations non enregistrées d’une image de votre bibliothèque sont gardées à part de la même façon si Pigoune s’arrête brusquement : il les propose à la prochaine ouverture de la bibliothèque, ou quand vous annotez de nouveau cette image, et la bibliothèque ne change pas tant que vous n’enregistrez pas.

#### Rouvrir les annotations plus tard

Sélectionnez un élément annoté et choisissez **Annoter…** (dans le panneau de détails ou le menu du clic droit). L’enregistrement met à jour le même élément. **Afficher l’original** ouvre votre gestionnaire de fichiers sur l’image intacte stockée dans la bibliothèque.

La grille, l’aperçu et l’onglet **Doublons** montrent l’image annotée, mais la recherche de doublons compare les originaux. Copier ou exporter l’image annotée donne un PNG où les annotations sont fusionnées avec l’image. L’original reste rangé à côté de l’image annotée : il suit celle-ci à la corbeille comme à la restauration, et compte dans l’espace utilisé par votre bibliothèque.

### Comparer avec l’original

Dans l’aperçu détaillé, une image annotée affiche un bouton en forme d’œil en bas à droite. **Maintenez**-le enfoncé pour voir l’image d’origine, puis relâchez : l’image annotée revient aussitôt.

C’est une vue momentanée, pas une bascule, pour que rien ne reste affiché par erreur : l’image annotée revient aussi si vous changez d’image, fermez l’aperçu ou quittez la fenêtre.

Rien n’est modifié ni enregistré. Le bouton est grisé si le fichier d’origine n’est pas disponible.

*Voir aussi : [Réutiliser vos éléments](#réutiliser-vos-éléments), [Raccourcis clavier](#raccourcis-clavier).* · [Retour au sommaire](#sommaire)

## Corbeille et annulation

Rien n’est perdu tant que vous ne videz pas la corbeille, et la plupart des modifications peuvent être annulées.

### La corbeille

Appuyez sur <kbd>Suppr</kbd>, ou choisissez **Mettre à la corbeille** dans le menu du clic droit, pour envoyer des éléments à la corbeille.

Ouvrez **Corbeille**, en bas de la barre latérale, pour restaurer des éléments, avec **Restaurer** dans le menu du clic droit ou dans le panneau de détails, ou pour la vider définitivement.

Les éléments de la corbeille peuvent encore être copiés, exportés ou ouverts avec une autre application, mais pas modifiés.

### Annuler et rétablir

| Pour… | Faites ceci |
|---|---|
| **Annuler** | Appuyez sur <kbd>Ctrl</kbd>+<kbd>Z</kbd>, cliquez sur **Annuler** en haut de la barre latérale, ou sur **Annuler** dans le message qui apparaît après une action. |
| **Rétablir** | Appuyez sur <kbd>Ctrl</kbd>+<kbd>Maj</kbd>+<kbd>Z</kbd> (ou <kbd>Ctrl</kbd>+<kbd>Y</kbd>), ou cliquez sur **Rétablir** à côté d’**Annuler** ou dans le message qui suit une annulation. |

Vous pouvez rétablir un changement annulé tant que vous n’en faites pas un autre.

#### Ce qui peut être annulé

- La mise à la corbeille, le déplacement, les tags, les favoris, le renommage, les notes et crédits.
- La création, le renommage, la personnalisation, le déplacement ou la suppression d’une collection, et le déplacement des éléments dans son ordre personnalisé.
- La création, la modification, la réorganisation ou la suppression d’une collection dynamique.

#### Bon à savoir

- Les imports ne s’annulent pas. Vider la corbeille, ou retirer de la bibliothèque un élément manquant dans l’onglet **Santé**, efface l’historique des annulations.
- L’historique garde les 100 derniers changements, jusqu’à la fermeture de la bibliothèque.
- Si un import sort un élément de la corbeille, sa mise à la corbeille précédente ne figure plus dans l’historique des annulations.
- La création d’une collection ne s’annule que tant qu’elle est vide. Dès qu’elle contient des éléments, utilisez plutôt **Supprimer…**. Une collection créée depuis **Ajouter à une collection…** fait exception : **Annuler** la retire, et les éléments qu’elle a reçus n’y sont plus rangés.
- Quand une annulation n’est plus possible, Pigoune le dit et laisse ce changement tel quel. Le <kbd>Ctrl</kbd>+<kbd>Z</kbd> suivant annule le changement d’avant. Si l’annulation a seulement échoué pour une raison passagère, comme un disque plein, le changement reste dans l’historique et vous pouvez réessayer.
- Le message qui suit une action ne compte que ce qui a vraiment changé : les éléments qui étaient déjà dans la collection, ou qui avaient déjà le tag, ne sont pas comptés.

*Voir aussi : [Organiser](#organiser), [Votre bibliothèque](#votre-bibliothèque).* · [Retour au sommaire](#sommaire)

## Votre bibliothèque

Une bibliothèque est un simple dossier dont le nom se termine par `.pigoune`. Tout ce que Pigoune garde pour vous s’y trouve.

### Ce qu’elle contient

- `files/` : une copie de chaque élément, avec son nom de fichier d’origine, rangée dans de petits sous-dossiers pour que même une très grande bibliothèque reste facile à manipuler.
- `library.db` : la base de données qui contient les collections, les tags et toutes les autres informations.
- `cache/` : les vignettes et les données d’analyse des images, que Pigoune peut refaire à tout moment.

### La déplacer

Comme tout se trouve dans ce dossier, une bibliothèque est **portable** : copiez-la sur un disque externe ou sur un autre ordinateur et ouvrez-la là-bas avec Pigoune. Fermez Pigoune avant de copier le dossier.

Une bibliothèque ne peut être ouverte que dans une seule fenêtre de Pigoune à la fois. Si vous la gardez dans un dossier synchronisé (Nextcloud, Syncthing…), fermez Pigoune sur un ordinateur avant de l’ouvrir sur un autre.

> [!NOTE]
> Une bibliothèque ouverte et mise à niveau avec un Pigoune plus récent ne peut plus être ouverte avec une version plus ancienne. Par exemple, une bibliothèque ouverte avec Pigoune 4.5 est refusée par Pigoune 4.4 et les versions plus anciennes. **Gérer la bibliothèque** indique quelles versions peuvent l’ouvrir. Faites une sauvegarde avant de mettre à jour si vous pensez revenir en arrière.

### La sauvegarder et la restaurer

Une sauvegarde met toute la bibliothèque dans une seule archive ZIP : les éléments, leurs collections, tags, notes et dates, et la corbeille si vous le souhaitez. Elle ne contient pas les vignettes, que Pigoune reconstruit. N’importe quel gestionnaire de fichiers peut ouvrir l’archive.

L’archive contient les images d’origine : ce que vous avez caché avec une annotation peut y être lu.

**Sauvegarder** : choisissez **Sauvegarder la bibliothèque…** dans le menu principal.

1. Sous **Enregistrer dans**, choisissez le dossier de destination. L’archive porte le nom de la bibliothèque et le jour, par exemple `Logos 2026-12-20.zip`, et ne remplace jamais un fichier existant.
2. Activez **Inclure la corbeille** pour garder aussi les éléments de la corbeille (désactivé au départ).
3. Laissez **Vérifier l’archive après sa création** activé pour que Pigoune relise l’archive et s’assure qu’elle est intacte. Cela prend un peu plus de temps.
4. Cliquez sur **Sauvegarder**. Une barre montre la progression, et vous pouvez annuler. La dernière page donne le nombre de fichiers et le poids, et **Afficher dans Fichiers** ouvre le dossier. Elle indique aussi combien d’éléments n’ont pas de fichier lisible et ne sont pas dans l’archive, s’il y en a : voir [Vérifier la santé de la bibliothèque](#vérifier-la-santé-de-la-bibliothèque).

**Dernière sauvegarde** donne la date de la dernière sauvegarde de cette bibliothèque faite sur cet ordinateur.

Pigoune ne se ferme pas pendant une sauvegarde ou une restauration : attendez qu’elle se termine ou annulez-la d’abord.

**Restaurer** : choisissez **Restaurer une sauvegarde…** dans le menu principal. Cela fonctionne même sans bibliothèque ouverte.

1. Choisissez le fichier de **Sauvegarde** (une archive ZIP faite par Pigoune) puis, sous **Restaurer dans**, le dossier de destination.
2. Cliquez sur **Restaurer**. Pigoune vérifie l’archive pendant la copie, et ne crée aucune bibliothèque si elle est endommagée.
3. **Ouvrir la bibliothèque** ouvre la bibliothèque restaurée.

Une restauration crée toujours une **nouvelle** bibliothèque à côté des autres, qui porte le nom de la bibliothèque d’origine (suivi de `(2)` si ce nom est déjà pris). Elle ne remplace jamais une bibliothèque existante. Pigoune refuse un fichier qui n’est pas une sauvegarde, une archive endommagée, et une sauvegarde faite par une version plus récente que la vôtre.

### Gérer la bibliothèque

Choisissez **Gérer la bibliothèque** dans le menu principal pour voir ce que contient la bibliothèque ouverte et vous en occuper. La fenêtre compte six onglets.

| Onglet | À quoi il sert |
|---|---|
| **Résumé** | Voir les chiffres et le palmarès de la bibliothèque |
| **Contenu** | Voir la répartition des formats et des couleurs |
| **Stockage** | Voir la place que la bibliothèque prend sur votre disque |
| **Santé** | Comparer les fichiers à la base de données |
| **Doublons** | Trouver les éléments qui se ressemblent |
| **Export** | Copier tous les éléments dans des dossiers |

<img src="../../data/screenshots/05.png" alt="L’onglet Résumé de Gérer la bibliothèque, en style sombre, avec le nombre d’éléments, de collections, de tags et de favoris, et le palmarès" width="720">

#### Résumé

Le nom et l’emplacement de la bibliothèque, le nombre d’éléments, de collections, de tags et de favoris, et le **Palmarès** : l’élément le plus lourd, le plus grand, le plus récent et le plus ancien. Cliquez sur l’un d’eux pour le voir dans la grille.

#### Contenu

Un graphique en anneau montre comment la place se répartit entre les formats, en poids ou en nombre d’éléments. L’onglet montre aussi le nombre d’images animées, de SVG et d’éléments dans la corbeille, et les couleurs détectées : pour chacune, le nombre d’éléments dont elle est une couleur principale.

#### Stockage

Une seule barre montre la place de la bibliothèque sur son disque, répartie entre les éléments, les vignettes, la base de données et la corbeille, à côté des autres fichiers et de l’espace libre.

En dessous figurent l’emplacement de la bibliothèque (avec des boutons pour le copier ou ouvrir son dossier), l’indication d’un disque amovible, la place prise par les vignettes, la date de création de la bibliothèque et les versions de Pigoune capables de l’ouvrir.

**Vider**, à côté des vignettes, libère leur place. Pigoune les recrée ensuite discrètement en arrière-plan, quand vous ne l’utilisez pas.

**Relire…**, à côté de **Texte des images**, relit entièrement le texte de toutes les images. C’est rarement nécessaire, car Pigoune relit déjà vos images quand vous changez les langues. C’est utile si le texte de certaines images semble faux ou absent. Vos fichiers, vos tags et vos notes ne sont pas touchés, et le texte déjà trouvé reste accessible à la recherche pendant la lecture. Cette ligne n’apparaît que si **Rechercher le texte des images** est activé.

### Vérifier la santé de la bibliothèque

L’onglet **Santé** compare les fichiers du disque avec la base de données de la bibliothèque.

<img src="../../data/screenshots/11.png" alt="L’onglet Santé qui liste un fichier manquant, un fichier endommagé et un fichier non référencé, chacun avec ses boutons" width="720">

**Vérifier** lit chaque fichier, sauf ceux de la corbeille, et liste :

- les fichiers **manquants** ;
- les fichiers **endommagés**, dont le contenu ne correspond plus à ce qui a été importé ;
- les fichiers **non référencés**, qui sont dans le dossier de la bibliothèque mais que la base de données ne connaît pas.

La vérification se fait en arrière-plan et peut être annulée. Elle ne modifie et ne supprime jamais rien d’elle-même. Les éléments qui sont dans la corbeille ne sont pas signalés : leurs fichiers sont supprimés quand vous la videz, et si vous restaurez un élément, la vérification suivante le contrôle de nouveau.

#### Corriger un problème

- **Ajouter** (ou **Tout ajouter**) remet un fichier non référencé dans la bibliothèque, dans **Non classés**, sans déplacer le fichier. **Ajouter** explique pourquoi quand un fichier ne peut pas être ajouté, par exemple quand ce n’est pas une image ; **Tout ajouter** donne seulement le nombre de ces fichiers.
- **Remplacer…** permet de choisir une copie saine d’un fichier manquant ou endommagé. Pigoune ne l’accepte que si son contenu est identique à ce qui a été importé, puis la place dans la bibliothèque en conservant le nom, les tags et les collections de l’élément.
- **Retirer…**, puis **Retirer de la bibliothèque**, enlève un élément manquant dont il ne reste aucune copie, après une confirmation qui précise que c’est définitif. Ce choix n’est jamais proposé pour un fichier endommagé, puisqu’il existe encore.
- **Mettre à la corbeille** est proposé à la place pour un fichier endommagé. Vous pouvez l’annuler depuis le message qui apparaît.

### Trouver les doublons

L’onglet **Doublons** regroupe les éléments qui se ressemblent, comme le même logo en PNG et en SVG, ou en deux tailles.

Pigoune analyse discrètement l’image de chaque élément en arrière-plan. Il travaille plus lentement pendant que vous l’utilisez, pour que tout reste fluide, et les très grandes images attendent que vous fassiez une petite pause. Quand vous fermez Pigoune, il garde ce qu’il a déjà trouvé et reprend à cet endroit la fois suivante. Une petite barre de progression au-dessus de **Corbeille**, dans la barre latérale, et l’onglet **Résumé** montrent où il en est. L’onglet **Doublons** indique combien d’éléments attendent encore.

#### Lancer la recherche

Cliquez sur **Rechercher**. Pigoune commence par analyser en détail, une seule fois, les éléments qui pourraient être des doublons, puis les compare, avec une barre de progression et un bouton **Annuler**. Il liste les groupes ; dans chacun, la plus grande image vient en premier.

- Un groupe montre ses six premiers éléments. **Afficher N de plus** en ajoute vingt à la fois, et les vignettes se chargent au fil du défilement.
- Pigoune affiche les vingt premiers groupes. S’il y en a d’autres, occupez-vous de ceux-là, puis relancez la recherche.
- Chaque groupe n’est qu’une suggestion : les éléments se ressemblent, ce qui ne les rend pas identiques.
- Pigoune compare les images en deux temps, puis marque chaque élément **Identique** ou **Probable** par rapport à l’élément à garder. Un groupe ne réunit que des éléments qui se ressemblent tous entre eux, et compte 40 éléments au plus.

#### Nettoyer un groupe

1. Choisissez l’élément à garder avec son bouton rond. La plus grande image est présélectionnée ; ce choix ne supprime rien.
2. Cochez la case **Mettre à la corbeille** de chaque élément à retirer. Rien n’est coché à votre place.
3. Cliquez sur **Mettre N éléments à la corbeille…**, qui apparaît dès qu’une case est cochée. Un récapitulatif montre ce qui est gardé et ce qui part à la corbeille, avec les collections, tags et notes qui partent avec lui : l’élément que vous gardez ne les récupère pas.
4. Confirmez. Seuls les éléments cochés sont déplacés, et **Annuler** ne change rien.

Un message permet d’annuler le déplacement : les éléments restent dans la corbeille jusqu’à ce que vous la vidiez, ou 30 jours si elle se vide automatiquement.

Si les éléments ont changé depuis la recherche, Pigoune ne déplace rien et relance la recherche.

Choisir une ligne affiche cet élément dans **Tout**.

#### Ignorer ce qui n’est pas un doublon

- **Ignorer le groupe** dans le menu **⋮** d’un groupe, ou **Pas un doublon** dans le menu **⋮** d’une ligne, empêche Pigoune de proposer ces éléments comme doublons les uns des autres. Le message permet d’annuler.
- **Ignorés (N)**, en haut de l’onglet, liste ce que vous avez ignoré. Chaque entrée est soit un groupe, soit un seul élément avec ceux dont il est écarté.
- **Ne plus ignorer** retire une seule entrée de cette liste, et **Tout réafficher…** les retire toutes.

Le bouton **Ignorés** reste là quand vous rouvrez **Gérer la bibliothèque**, et **Annuler** (<kbd>Ctrl</kbd>+<kbd>Z</kbd>) met la liste à jour.

<details>
<summary>Ce que change « Ignorer »</summary>

Ignorer un groupe ne concerne que les éléments de ce groupe. Ils ne sont plus proposés ensemble, ni avec les autres éléments qui leur ressemblent, et ces autres éléments restent proposés dans leurs propres groupes. Une nouvelle image qui ressemble à l’un d’eux reste proposée avec celui-ci.

</details>

#### Exclure une collection

- Faites un clic droit sur une collection dans la barre latérale et choisissez **Exclure de la recherche de doublons**, puis confirmez. Ses sous-collections suivent.
- Le bouton **Exclues** de l’onglet **Doublons** liste les collections exclues, avec leur emplacement et le nombre de sous-collections qui les suivent. **Inclure** remet une collection, et **Annuler** fonctionne aussi.
- **Inclure dans la recherche de doublons** dans le menu du clic droit fait la même chose depuis la barre latérale. Pour une sous-collection exclue par son parent, le menu nomme ce parent.
- Un élément n’est exclu que si **toutes** les collections auxquelles il appartient le sont. Un élément sans collection, ou dans une autre, est toujours comparé.
- L’onglet **Doublons** indique aussi combien de collections sont exclues. Cela ne change ni **Trouver des éléments similaires…**, ni les doublons repérés à l’import.

### Exporter toute la bibliothèque

L’onglet **Export** copie tous les éléments dans un dossier de votre choix.

- Pigoune crée un dossier au nom de la bibliothèque, avec un sous-dossier par collection et sous-collection, et y place les fichiers d’origine. L’onglet montre un exemple tiré de votre propre bibliothèque.
- Les éléments qui n’appartiennent à aucune collection vont dans un dossier **Non classés**. Un élément qui appartient à plusieurs collections est copié dans chacune. Les éléments à la corbeille sont laissés de côté.
- Une image annotée est exportée avec son original **et** une copie de l’image annotée. Voir [Cacher ce qui est privé](#cacher-ce-qui-est-privé).
- Rien n’est jamais écrasé : si un dossier du même nom existe déjà, l’export est créé sous le nom `Nom (2)`. Le bouton est grisé quand la bibliothèque est vide.
- Une fenêtre indique le nombre de fichiers déjà copiés et propose **Annuler**. Si vous annulez, les fichiers déjà copiés restent dans le dossier.
- Quand au moins une image a un auteur, une licence ou une source, Pigoune propose **Ajouter un tableau des crédits**, désactivé au départ. Cela ajoute un fichier `Crédits.csv`, qu’un tableur peut ouvrir, avec le fichier, le nom, l’auteur, la licence et la source de chaque image. Vos notes n’y figurent jamais. L’export d’une seule collection propose la même chose.

> [!NOTE]
> Les tags, notes et favoris restent dans Pigoune : ce n’est donc pas une sauvegarde complète. Pour cela, utilisez **Sauvegarder la bibliothèque…** (voir [La sauvegarder et la restaurer](#la-sauvegarder-et-la-restaurer)).

*Voir aussi : [Préférences](#préférences), [Réutiliser vos éléments](#réutiliser-vos-éléments).* · [Retour au sommaire](#sommaire)

## Préférences

Ouvrez les **Préférences** depuis le menu principal, ou appuyez sur <kbd>Ctrl</kbd>+<kbd>,</kbd>. Les réglages sont répartis sur quatre pages. La loupe en haut retrouve un réglage par son nom.

### Général

| Réglage | Ce qu’il fait |
|---|---|
| **Langue de l’interface** | La langue de Pigoune : celle de votre système ou une autre. Le changement s’applique au prochain démarrage ; **Redémarrer** l’applique tout de suite. Quelques fenêtres fournies par GNOME, comme celle qui permet de choisir un dossier, peuvent rester dans la langue du système. |
| **Rouvrir la dernière bibliothèque** | Au lancement, ouvre la bibliothèque laissée ouverte. Désactivez-le pour partir de la page d’accueil. |
| **Bibliothèques récentes** | Combien de bibliothèques récentes le menu principal et la page d’accueil proposent, de 0 à 8. Choisissez 0 pour désactiver la liste. |
| **Rouvrir la dernière entrée** | Une bibliothèque s’ouvre sur l’entrée de la barre latérale utilisée la dernière fois (une collection ou un tag, par exemple) plutôt que sur **Tout**. |
| **Afficher les nouveautés après une mise à jour** | Une courte fenêtre présente les principales nouveautés au premier démarrage d’une nouvelle version. La fenêtre **À propos** garde les nouveautés de la version en cours. |
| **Confirmer avant de vider la corbeille** | Demande confirmation avant que la corbeille soit vidée. |
| **Vider automatiquement la corbeille** | Les éléments sont supprimés définitivement après 30 jours dans la corbeille. Désactivé au départ. |

### Affichage

#### Options de la grille

| Réglage | Ce qu’il fait |
|---|---|
| **Afficher le nom des éléments** | Affiche le nom sous chaque vignette. Quand les noms sont masqués, survolez une vignette pour voir son nom. |
| **Noms des éléments cliquables** | Le nom réagit au clic, au double-clic et au glisser-déposer comme la vignette. Si vous désactivez ce réglage, le nom compte comme de l’espace vide. Visible seulement quand les noms sont affichés. |
| **Afficher les formats** | Une pastille indique le format de chaque élément (SVG, PNG…) sur sa vignette. |
| **Fond des vignettes** | Le fond par défaut, blanc, gris, noir ou damier, pour voir les images blanches ou noires et les zones transparentes. |
| **Animer les vignettes au survol** | Désactivez-le si les vignettes qui bougent vous distraient. Les animations se jouent toujours dans le panneau de détails et l’aperçu. |

Quand les noms ne sont pas cliquables, seule la vignette réagit aux clics, aux doubles-clics et au glisser-déposer, et un rectangle de sélection peut partir du nom.

#### Options de la liste

| Réglage | Ce qu’il fait |
|---|---|
| **Densité des lignes** | La hauteur des lignes de la liste : **Compacte**, **Standard** ou **Confortable**. Elle s’applique aussitôt. |
| **Afficher le pied de page de la liste** | Une ligne sous la liste donne le nombre et le poids des éléments affichés et sélectionnés. |

#### Taille des vignettes

| Réglage | Ce qu’il fait |
|---|---|
| **Dans la liste** | La taille de la vignette de chaque ligne : Petite, Moyenne ou Grande. |
| **Dans la mosaïque** | La hauteur des lignes de vignettes : Petite, Moyenne ou Grande. |

#### Options de la mosaïque

| Réglage | Ce qu’il fait |
|---|---|
| **Espacement** | L’espace entre les vignettes : **Serré**, **Normal** ou **Aéré**. Il s’applique aussitôt. |

#### Options de la barre latérale

| Réglage | Ce qu’il fait |
|---|---|
| **Afficher le nombre d’éléments** | Affiche un nombre à côté de chaque entrée. Pendant une recherche ou un filtre, seuls les éléments qui correspondent sont comptés. |
| **Afficher les tags** | Désactivez-le pour masquer la section des tags. Les tags restent visibles dans le panneau de détails, et la recherche les trouve toujours. |
| **Afficher les collections dynamiques** | Désactivez-le pour masquer cette section. Vos collections dynamiques sont conservées et reviennent quand vous le réactivez. |

Les tags qui n’ont aucun élément correspondant sont estompés pendant une recherche ou un filtre.

### Comportement

| Réglage | Ce qu’il fait |
|---|---|
| **Ouvrir les éléments au double-clic** | Un double-clic ouvre l’élément dans son application par défaut au lieu de l’aperçu. <kbd>Espace</kbd> ouvre toujours l’aperçu. |
| **Rechercher dans toute la bibliothèque** | La recherche et les filtres portent sur toute la bibliothèque, pas seulement sur l’entrée sélectionnée, sauf dans la corbeille et dans les collections dynamiques. |
| **Rechercher le texte des images** | Retrouve les images d’après le texte qu’elles contiennent, voir [Le texte des images](#le-texte-des-images). Le désactiver efface le texte déjà lu. |
| **Langues à lire** | Les langues du texte de vos images. Visible quand le réglage précédent est activé. |
| **Garder les captures d’écran uniquement dans Pigoune** | Supprime la copie que votre bureau enregistre d’une capture faite avec Pigoune, voir [Faire une capture d’écran](#faire-une-capture-décran). Désactivé par défaut. |
| **Dossier des captures d’écran de votre bureau** | Le dossier où votre bureau enregistre ses captures d’écran. Visible dans le Flatpak quand le réglage précédent est activé. |

**Rechercher dans toute la bibliothèque** est activé par défaut, et la pastille du champ de recherche permet d’en changer à tout moment.

### Raccourcis

La plupart des raccourcis listés dans [Raccourcis clavier](#raccourcis-clavier) peuvent être modifiés ici. Sélectionnez une action, puis appuyez sur la nouvelle combinaison de touches.

- Pigoune refuse une combinaison déjà utilisée par une autre action, en vous disant laquelle.
- Il refuse aussi une lettre seule, car taper dans la grille lance une recherche. Utilisez <kbd>Ctrl</kbd> ou <kbd>Alt</kbd> avec une touche, ou une touche de fonction.
- Il refuse les touches qu’il garde pour lui, comme <kbd>F2</kbd>, <kbd>F10</kbd> et <kbd>F11</kbd>.
- Un bouton à côté d’un raccourci modifié rétablit sa valeur par défaut, et **Rétablir tous les raccourcis** les rétablit tous.
- Les raccourcis standards (copier, coller, tout sélectionner, annuler, rétablir et quitter) sont affichés avec un cadenas et ne peuvent pas être modifiés.
- Quelques actions, comme importer un dossier, exporter ou restaurer des éléments, n’ont aucun raccourci tant que vous ne leur en donnez pas un.

### Style et couleurs

Les trois boutons ronds en haut du menu principal choisissent le style : **Suivre le système** (par défaut), **Thème clair** ou **Thème sombre**. Le choix s’applique tout de suite et est retenu. La page d’accueil les propose aussi.

La couleur d’accentuation ne se règle pas dans les Préférences : Pigoune suit celle que vous choisissez dans les **Paramètres** de GNOME, rubrique **Apparence**. Elle colore les sélections, les interrupteurs et les surlignages.

*Voir aussi : [Raccourcis clavier](#raccourcis-clavier), [Votre bibliothèque](#votre-bibliothèque).* · [Retour au sommaire](#sommaire)

## Raccourcis clavier

Appuyez sur <kbd>Ctrl</kbd>+<kbd>?</kbd> pour voir les raccourcis de Pigoune. La plupart peuvent être modifiés dans les **Préférences**, sur la page **Raccourcis**. Les touches de l’aperçu sont aussi décrites dans [L’aperçu détaillé](#laperçu-détaillé).

### Bibliothèques et import

| Action | Raccourci |
|---|---|
| Nouvelle bibliothèque | <kbd>Ctrl</kbd>+<kbd>N</kbd> |
| Ouvrir une bibliothèque | <kbd>Ctrl</kbd>+<kbd>O</kbd> |
| Importer des fichiers | <kbd>Ctrl</kbd>+<kbd>I</kbd> |
| Coller des fichiers ou une image pour les importer | <kbd>Ctrl</kbd>+<kbd>V</kbd> |

### Parcourir

| Action | Raccourci |
|---|---|
| Rechercher | <kbd>Ctrl</kbd>+<kbd>F</kbd> |
| Depuis le champ de recherche, aller au premier résultat | <kbd>Entrée</kbd> |
| Aller à une collection ou à un tag | <kbd>Ctrl</kbd>+<kbd>G</kbd> |
| Aperçu détaillé | <kbd>Espace</kbd> ou <kbd>Entrée</kbd> |
| Tout sélectionner / tout désélectionner | <kbd>Ctrl</kbd>+<kbd>A</kbd> / <kbd>Échap</kbd> |
| Copier | <kbd>Ctrl</kbd>+<kbd>C</kbd> |
| Vignettes plus grandes / plus petites | <kbd>Ctrl</kbd>+<kbd>+</kbd> / <kbd>Ctrl</kbd>+<kbd>-</kbd>, ou <kbd>Ctrl</kbd>+molette |
| Grille / mosaïque / liste | <kbd>Ctrl</kbd>+<kbd>1</kbd> / <kbd>Ctrl</kbd>+<kbd>2</kbd> / <kbd>Ctrl</kbd>+<kbd>3</kbd> |
| Menu contextuel | <kbd>Menu</kbd> ou <kbd>Maj</kbd>+<kbd>F10</kbd> |

### Ranger vos éléments

| Action | Raccourci |
|---|---|
| Renommer l’élément sélectionné (ou tous les éléments sélectionnés) | <kbd>F2</kbd> |
| Ajouter aux favoris ou en retirer | <kbd>Ctrl</kbd>+<kbd>D</kbd> |
| Ajouter un tag | <kbd>Ctrl</kbd>+<kbd>T</kbd> |
| Ajouter à une collection | <kbd>Ctrl</kbd>+<kbd>K</kbd> |
| Déplacer vers une collection (depuis **Tout**, **Non classés** ou une collection) | <kbd>Ctrl</kbd>+<kbd>M</kbd> |
| Avancer ou reculer dans un ordre personnalisé | <kbd>Alt</kbd>+<kbd>←</kbd> ou <kbd>Alt</kbd>+<kbd>→</kbd> |
| Mettre à la corbeille | <kbd>Suppr</kbd> |

### Barre latérale

| Action | Raccourci |
|---|---|
| Renommer ou modifier l’entrée sélectionnée | <kbd>F2</kbd> |
| Supprimer la collection, la collection dynamique ou le tag sélectionné | <kbd>Suppr</kbd> |
| Passer d’une entrée à l’autre | <kbd>Haut</kbd> / <kbd>Bas</kbd> |
| Passer d’un tag à l’autre | Les quatre flèches, <kbd>Début</kbd> / <kbd>Fin</kbd> |
| Déplier ou replier une entrée | <kbd>Droite</kbd> / <kbd>Gauche</kbd> |

### Annotation

| Action | Raccourci |
|---|---|
| Faire une capture d’écran à annoter | <kbd>Ctrl</kbd>+<kbd>Maj</kbd>+<kbd>S</kbd> |
| Coller une image à annoter | <kbd>Ctrl</kbd>+<kbd>Maj</kbd>+<kbd>V</kbd> |
| Annoter l’image sélectionnée | <kbd>Ctrl</kbd>+<kbd>E</kbd> |
| Copier l’image annotée | <kbd>Ctrl</kbd>+<kbd>Maj</kbd>+<kbd>C</kbd> |
| Exporter l’image annotée | <kbd>Ctrl</kbd>+<kbd>Maj</kbd>+<kbd>E</kbd> |
| Modifier le texte sélectionné | <kbd>Entrée</kbd> ou <kbd>F2</kbd> |
| Sélectionner plusieurs annotations | <kbd>Ctrl</kbd>+clic |
| Sélectionner toutes les annotations | <kbd>Ctrl</kbd>+<kbd>A</kbd> |
| Copier l’annotation sélectionnée, puis la coller, même sur une autre image | <kbd>Ctrl</kbd>+<kbd>C</kbd>, <kbd>Ctrl</kbd>+<kbd>V</kbd> |
| Dupliquer l’annotation sélectionnée | <kbd>Ctrl</kbd>+<kbd>Maj</kbd>+<kbd>D</kbd> |
| Supprimer l’annotation sélectionnée | <kbd>Suppr</kbd> ou <kbd>Retour arrière</kbd> |
| Avancer, reculer d’un plan | <kbd>Ctrl</kbd>+<kbd>]</kbd> / <kbd>Ctrl</kbd>+<kbd>[</kbd> |
| Mettre au premier plan, à l’arrière-plan | <kbd>Ctrl</kbd>+<kbd>Maj</kbd>+<kbd>]</kbd> / <kbd>Ctrl</kbd>+<kbd>Maj</kbd>+<kbd>[</kbd> |
| Renommer le calque sélectionné dans la liste | <kbd>F2</kbd> |
| Déplacer l’annotation sélectionnée | Touches fléchées |
| Zoomer, dézoomer | <kbd>+</kbd> / <kbd>-</kbd> |
| Ajuster à la fenêtre, taille réelle | <kbd>0</kbd> / <kbd>1</kbd> |
| Afficher ou masquer le panneau de l’éditeur | <kbd>F9</kbd> |

Les lettres des outils sont dans la même fenêtre, et décrites dans [Annoter](#annoter).

### Partout

| Action | Raccourci |
|---|---|
| Annuler | <kbd>Ctrl</kbd>+<kbd>Z</kbd> |
| Rétablir | <kbd>Ctrl</kbd>+<kbd>Maj</kbd>+<kbd>Z</kbd> ou <kbd>Ctrl</kbd>+<kbd>Y</kbd> |
| Aide | <kbd>F1</kbd> |
| Préférences | <kbd>Ctrl</kbd>+<kbd>,</kbd> |
| Fermer la fenêtre | <kbd>Ctrl</kbd>+<kbd>W</kbd> |
| Quitter | <kbd>Ctrl</kbd>+<kbd>Q</kbd> |

*Voir aussi : [Préférences](#préférences).* · [Retour au sommaire](#sommaire)

## Questions et réponses

### Puis-je supprimer mes fichiers d’origine après les avoir importés ?

Oui. Pigoune travaille sur ses propres copies, rangées dans la bibliothèque.

### Annoter une image modifie-t-il mon original ?

Non. Les annotations, flou et pixelisation compris, sont conservées à côté de l’original, qui reste exactement tel qu’il a été importé. Lisez [Cacher ce qui est privé](#cacher-ce-qui-est-privé) avant de partager une image annotée.

### Pigoune envoie-t-il quelque chose sur internet ?

Non. Pigoune fonctionne entièrement hors ligne, sans compte et sans télémétrie. La recherche de mises à jour n’est jamais faite par Pigoune lui-même : Flatpak, votre gestionnaire de paquets ou un gestionnaire d’AppImage s’en charge, et demande seulement au dépôt de Pigoune ou aux publications GitHub si une nouvelle version existe.

### Comment mettre Pigoune à jour ?

L’application Logiciels s’en charge : elle propose chaque nouvelle version, et l’installe toute seule si les mises à jour automatiques sont activées. `flatpak update` l’installe aussi.

Si Pigoune reste ouvert, une bannière en haut de la fenêtre annonce aussi la nouvelle version dans la demi-heure. Cliquez sur **Mettre à jour**, attendez la fin de l’installation, puis cliquez sur **Redémarrer**.

Cela concerne la version Flatpak, celle que nous recommandons. Si vous avez installé le paquet RPM ou DEB depuis le dépôt de Pigoune, votre système le met à jour avec le reste : `sudo dnf upgrade` (ou `sudo zypper update`) et `sudo apt upgrade`. Si vous l’avez installé depuis un fichier téléchargé, téléchargez le suivant et installez-le de la même façon. L’AppImage peut être mise à jour avec un gestionnaire d’AppImage comme AppImageUpdate ou AppManager. Les commandes d’installation sont dans le [README](https://github.com/Gor3pig/Pigoune/blob/main/README.fr.md#installation).

### Puis-je revenir à une version plus ancienne après la mise à jour ?

Oui, mais seulement avec une copie de votre bibliothèque faite avant la mise à jour. Certaines versions convertissent la bibliothèque à un nouveau format la première fois qu’elles l’ouvrent, et les versions plus anciennes ne peuvent alors plus la lire. C’est le cas de Pigoune 4.5, qui retient l’ordre que vous donnez à vos collections : Pigoune 4.4 et les versions plus anciennes refusent une bibliothèque ouverte avec Pigoune 4.5, ainsi qu’une sauvegarde faite avec cette version.

Avant de mettre à jour, fermez Pigoune et copiez le dossier de la bibliothèque. Pour revenir en arrière, ouvrez cette copie avec l’ancienne version.

### Pourquoi Pigoune propose-t-il de réparer ma bibliothèque ?

Pigoune a été interrompu pendant qu’il écrivait, par une coupure de courant par exemple. Assurez-vous que la bibliothèque n’est pas ouverte dans une autre application, comme une seconde version de Pigoune, puis cliquez sur **Réparer et ouvrir**. Pigoune annule seulement la modification inachevée : tout ce qui était enregistré avant est conservé. Le bouton devient disponible au bout de trois secondes.

La version Flatpak pose cette question pour une bibliothèque rangée hors de son dossier privé. Dans les autres cas, la réparation se fait toute seule.

### Pourquoi Pigoune dit-il qu’un fichier est illisible ?

Le fichier est endommagé, ou n’est pas vraiment dans le format qu’indique son nom. Pigoune vérifie le contenu de chaque image, pas seulement son extension.

### J’ai importé deux fois le même fichier. Où est la deuxième copie ?

Il n’y en a pas. Pigoune reconnaît les doublons et ajoute plutôt l’élément existant à la collection visée.

### Comment signaler un bug ou proposer une idée ?

Ouvrez un ticket (*issue*) sur [GitHub](https://github.com/Gor3pig/Pigoune/issues).

*Voir aussi : [Premiers pas](#premiers-pas).* · [Retour au sommaire](#sommaire)
