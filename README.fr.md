<div align="center">

<img src="data/icons/pigoune-256x256.png" alt="Pigoune" width="160" height="160">

# Pigoune

**P**lateforme d'**I**cônes et **G**raphismes **O**rganisée, **U**nifiée, **N**ative et **É**légante

*Tous vos éléments graphiques, rangés et à portée de main.*

[![Licence : GPL v3](https://img.shields.io/badge/licence-GPL--3.0-3584e4?style=for-the-badge)](COPYING)
[![GNOME](https://img.shields.io/badge/GNOME-51-4a86cf?style=for-the-badge&logo=gnome&logoColor=white)](https://www.gnome.org)
[![Rust](https://img.shields.io/badge/Rust-GTK4%20%C2%B7%20libadwaita-e66100?style=for-the-badge&logo=rust&logoColor=white)](https://gtk-rs.org)
[![Dernière version](https://img.shields.io/github/v/release/Gor3pig/Pigoune?style=for-the-badge&label=version&color=9141ac&logo=flatpak&logoColor=white)](https://github.com/Gor3pig/Pigoune/releases/latest)

[English](README.md) · **Français**

[Site web](https://gor3pig.github.io/Pigoune/fr/) · [Guide d’utilisation](help/fr/README.md) · [Fonctionnalités](#fonctionnalités) · [Principes](#principes) · [Installation](#installation) · [Contribuer](#contribuer)

<img src="data/screenshots/01.png" alt="La fenêtre principale de Pigoune" width="860">

</div>

---

## Pigoune, c’est quoi ?

Des icônes dans `Téléchargements`, des logos dans un vieux dossier de projet, un SVG perdu
quelque part sur le bureau… **Pigoune rassemble tout ça dans une seule bibliothèque**, bien
rangée et agréable à parcourir. Vos fichiers d’origine ne sont jamais touchés.

## Fonctionnalités

<table>
<tr>
<td width="33%" valign="top">

**Déposer**<br>Fichiers et dossiers, tous les formats courants, doublons repérés, ou « Ouvrir avec » depuis Fichiers.

</td>
<td width="33%" valign="top">

**Organiser**<br>Collections, collections dynamiques, tags imbriqués, favoris, renommage en lot.

</td>
<td width="33%" valign="top">

**Retrouver**<br>Recherche et filtres instantanés, même parmi des milliers, y compris depuis la recherche de GNOME, et même par le texte contenu dans vos images.

</td>
</tr>
<tr>
<td width="33%" valign="top">

**Réutiliser**<br>Glisser, copier, exporter, convertir, ou en faire un fond d’écran.

</td>
<td width="33%" valign="top">

**Annoter**<br>Faites une capture d’écran ou ouvrez une image, puis ajoutez flèches, texte, bulles de BD et flou ; l’original n’est jamais touché.

</td>
<td width="33%" valign="top">

**Admirer**<br>Grille, mosaïque ou liste, aperçu avec zoom, animations au survol, corbeille et annulation, et une sauvegarde de votre bibliothèque en un seul fichier.

</td>
</tr>
</table>

### Retrouvez le texte de vos images

Tapez *facture* : Pigoune trouve la capture, le document scanné ou l’affiche où ce mot est écrit,
y compris le texte de vos annotations. Vos images sont lues uniquement sur votre ordinateur, rien
n’est envoyé nulle part. L’option reste coupée tant que vous ne l’activez pas, dans **Préférences ›
Comportement › Rechercher le texte des images**. [En savoir plus](help/fr/README.md#le-texte-des-images)

<p align="center"><b><a href="help/fr/README.md">Lire le guide d’utilisation →</a></b><br>Tout ce que Pigoune sait faire, pas à pas.</p>

## Principes

**Originaux jamais modifiés** · **100 % local, sans compte** · **Bibliothèques portables** · **Pensé pour GNOME**

## Installation

### Recommandé : Flatpak

Flatpak est la façon recommandée d’installer Pigoune. Il fonctionne sur toutes les distributions,
l’application Logiciels met Pigoune à jour avec des mises à jour signées, et l’application tourne
dans un bac à sable complet. Préférez-le dès que vous le pouvez.

#### 1. Préparer Flatpak

Fedora, Linux Mint, Pop!_OS et beaucoup d’autres distributions intègrent déjà Flatpak. Sur Ubuntu et
quelques autres, suivez d’abord le [guide officiel pour votre distribution](https://flathub.org/setup),
puis redémarrez votre session.

#### 2. Installer Pigoune

Ouvrez [pigoune.flatpakref](https://gor3pig.github.io/Pigoune/pigoune.flatpakref) avec l’application Logiciels,
ou lancez cette commande :

```sh
flatpak install --user https://gor3pig.github.io/Pigoune/pigoune.flatpakref
```

#### 3. Rester à jour

Pigoune est mis à jour comme vos autres applications : l’application Logiciels propose chaque nouvelle version, et chaque mise à jour est signée. Le fichier
`.flatpak` de chaque version est aussi joint à sa
[publication sur GitHub](https://github.com/Gor3pig/Pigoune/releases), et vous pouvez compiler Pigoune
vous-même en suivant [CONTRIBUTING.md](CONTRIBUTING.md).

Pigoune fonctionne sous toute distribution Linux qui accepte Flatpak, sur un PC 64 bits Intel ou
AMD. Il n’existe pas de version pour Windows, macOS ni pour les appareils ARM. L’application est disponible
en 8 langues.

### Autres formats

Chaque publication contient aussi un paquet RPM, un paquet DEB et une AppImage. Ce sont des choix
secondaires pour celles et ceux qui ne peuvent pas utiliser Flatpak : seul le Flatpak se met à jour
tout seul depuis Logiciels, mais les paquets RPM et DEB viennent avec un dépôt signé à ajouter une fois, et
l’AppImage peut être mise à jour avec un gestionnaire d’AppImage. Flatpak reste le format recommandé
et le mieux pris en charge.

#### Paquet RPM

Chaque [publication](https://github.com/Gor3pig/Pigoune/releases) contient aussi un paquet `.rpm`
pour Fedora 44 et suivantes et pour openSUSE Tumbleweed, qui fournissent le GTK 4.22 et la
libadwaita 1.9 dont Pigoune a besoin. Les distributions plus anciennes, comme openSUSE Leap, RHEL,
AlmaLinux et Rocky Linux, sont trop anciennes. Pour recevoir les mises à jour avec le reste du système, ajoutez le dépôt signé de
Pigoune et installez depuis celui-ci :

```sh
sudo curl -fsSL https://gor3pig.github.io/Pigoune/rpm/pigoune.repo -o /etc/yum.repos.d/pigoune.repo
sudo dnf install pigoune
```

Sous openSUSE Tumbleweed, lancez plutôt `sudo zypper addrepo https://gor3pig.github.io/Pigoune/rpm/pigoune.repo` puis
`sudo zypper install pigoune`. Vous pouvez aussi télécharger le paquet de la publication et
l’installer avec `sudo dnf install ./pigoune-*.rpm`, ou sous openSUSE avec
`sudo zypper install --allow-unsigned-rpm ./pigoune-*.rpm`, car ce fichier n’est pas signé ; il ne se met alors
pas à jour tout seul.

#### Paquet DEB

Chaque publication contient aussi un paquet `.deb` pour Ubuntu 26.04 LTS et suivantes et pour Debian
testing (et la prochaine Debian stable), qui fournissent le GTK 4.22 et la libadwaita 1.9 dont
Pigoune a besoin. Ubuntu 24.04 LTS et Debian 13 sont trop anciennes. Pour recevoir les mises à jour
avec `apt upgrade`, ajoutez le dépôt signé de Pigoune et installez depuis celui-ci :

```sh
sudo install -d -m 0755 /etc/apt/keyrings
sudo curl -fsSL https://gor3pig.github.io/Pigoune/pigoune-packages.asc -o /etc/apt/keyrings/pigoune.asc
echo "deb [signed-by=/etc/apt/keyrings/pigoune.asc] https://gor3pig.github.io/Pigoune/apt stable main" | sudo tee /etc/apt/sources.list.d/pigoune.list
sudo apt update
sudo apt install pigoune
```

Vous pouvez aussi télécharger le paquet de la publication et l’installer avec
`sudo apt install ./pigoune_*_amd64.deb` ; il ne se met alors pas à jour tout seul.

#### AppImage

Chaque publication contient aussi une `AppImage` qui fonctionne sur la plupart des distributions
récentes pour PC 64 bits Intel ou AMD, y compris celles trop anciennes pour les paquets ci-dessus
(elle embarque son propre GTK, sa libadwaita, ses décodeurs d’images, Ghostscript et Tesseract).
Téléchargez-la, rendez-la exécutable et lancez-la :

```sh
chmod +x Pigoune-*-x86_64.AppImage
./Pigoune-*-x86_64.AppImage
```

Elle a besoin de FUSE 3 (la commande `fusermount3`, présente sur la plupart des bureaux) ; sans lui,
lancez-la avec `APPIMAGE_EXTRACT_AND_RUN=1`. Elle ne se met pas à jour toute seule (voir plus bas), n’apparaît ni
dans le menu des applications ni dans la recherche de GNOME et, contrairement aux autres formats,
elle décode les images sans le bac à sable supplémentaire. Préférez Flatpak quand c’est possible.

Elle embarque ses informations de mise à jour et chaque publication joint un fichier `.AppImage.zsync` :
des outils comme [AppImageUpdate](https://github.com/AppImageCommunity/AppImageUpdate) ou
[AppManager](https://github.com/kem-a/AppManager) peuvent donc repérer les nouvelles versions et ne
télécharger que ce qui a changé. Pigoune ne cherche jamais lui-même de mise à jour, et ces mises à jour
ne sont pas signées, contrairement à celles du dépôt Flatpak.

## Guide d’utilisation

Le [guide d’utilisation](help/fr/README.md) présente pas à pas tout ce que Pigoune sait faire.
Dans l’application, il s’ouvre aussi depuis le menu principal ou avec <kbd>F1</kbd>.

## Contribuer

Pigoune est un logiciel libre, et toute aide est la bienvenue : signaler un bug, proposer une
idée, traduire l’interface ou améliorer le code. Trois guides en anglais vous accompagnent :
[CONTRIBUTING.md](CONTRIBUTING.md) explique comment compiler Pigoune et proposer une modification,
[ARCHITECTURE.md](ARCHITECTURE.md) présente l’organisation du code et
[po/README.md](po/README.md) explique comment traduire Pigoune.

## Licence

Pigoune est un logiciel libre distribué sous licence [GNU GPL v3 ou ultérieure](COPYING).

Les icônes des collections et des outils d’annotation viennent de [Phosphor Icons](https://phosphoricons.com), distribuées
sous [licence MIT](crates/pigoune-app/icons/LICENSE-phosphor).

Les paquets Flatpak et AppImage contiennent aussi [Ghostscript](https://ghostscript.com), distribué
sous [licence GNU AGPL v3](https://www.gnu.org/licenses/agpl-3.0.fr.html), que Pigoune lance comme
programme séparé pour dessiner les fichiers PDF, EPS et AI. Dans le Flatpak, il est compilé à partir
de l’archive officielle des sources, dont la somme de contrôle est figée dans
`build-aux/io.github.gor3pig.Pigoune.json` ; dans l’AppImage, il vient des paquets d’Ubuntu.

Les paquets Flatpak et AppImage contiennent [Tesseract](https://github.com/tesseract-ocr/tesseract) et
ses modèles de langues, distribués sous [licence Apache 2.0](https://www.apache.org/licenses/LICENSE-2.0),
que Pigoune lance comme programme séparé pour lire le texte des images.

La police de BD des bulles vient de [Comic Neue](https://github.com/crozynski/comicneue),
distribuée sous [licence SIL Open Font](data/fonts/LICENSE-comic-neue).

