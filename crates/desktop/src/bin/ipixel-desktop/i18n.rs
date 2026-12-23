//! Interface language: English, or French when the system asks for it.

use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Language {
    English,
    French,
}

fn language() -> Language {
    static LANGUAGE: OnceLock<Language> = OnceLock::new();
    *LANGUAGE.get_or_init(|| {
        // Same precedence as gettext: LANGUAGE, LC_ALL, LC_MESSAGES, LANG.
        let preferred = ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"]
            .into_iter()
            .filter_map(|variable| std::env::var(variable).ok())
            .find(|value| !value.is_empty())
            .unwrap_or_default();
        if preferred.starts_with("fr") {
            Language::French
        } else {
            Language::English
        }
    })
}

/// The interface text for `english` in the user's language.
pub fn tr(english: &'static str) -> &'static str {
    match language() {
        Language::English => english,
        Language::French => french(english).unwrap_or(english),
    }
}

/// [`tr`] with `{0}`, `{1}`… replaced by `values`.
pub fn tr_with(english: &'static str, values: &[&str]) -> String {
    values
        .iter()
        .enumerate()
        .fold(tr(english).to_owned(), |text, (index, value)| {
            text.replace(&format!("{{{index}}}"), value)
        })
}

fn french(english: &str) -> Option<&'static str> {
    FRENCH
        .iter()
        .find(|(source, _)| *source == english)
        .map(|(_, translation)| *translation)
}

/// English text and its French translation.
const FRENCH: &[(&str, &str)] = &[
    ("Demos", "Démos"),
    ("Demo", "Démo"),
    ("3D cubes", "Cubes 3D"),
    ("Falling blocks", "Blocs qui tombent"),
    ("Spinning text", "Texte qui tourne"),
    ("Words in flames", "Mots dans les flammes"),
    ("Words, separated by |", "Mots, séparés par |"),
    ("Size", "Taille"),
    ("Font not found: {0}", "Police introuvable : {0}"),
    (
        "{0} s of animation, {1} KB, about {2} s to send",
        "{0} s d'animation, {1} Ko, environ {2} s d'envoi",
    ),
    ("Image", "Image"),
    ("Animation", "Animation"),
    ("Text", "Texte"),
    (
        "{0} saved in slot {1}",
        "{0} enregistré(e) dans l'emplacement {1}",
    ),
    ("Program slot", "Emplacement de programme"),
    ("Save in slot", "Enregistrer dans l'emplacement"),
    ("Live", "En direct"),
    (
        "Show every change on the display right away",
        "Afficher chaque changement tout de suite",
    ),
    (
        "\"{0}\" is not a slot number",
        "« {0} » n'est pas un numéro d'emplacement",
    ),
    ("24-hour format", "Format 24 heures"),
    ("Animation failed: {0}", "Animation impossible : {0}"),
    ("Background", "Fond"),
    ("Blink", "Clignote"),
    ("Bluetooth LED display", "Display LED Bluetooth"),
    ("Breathe", "Respire"),
    ("Bold", "Gras"),
    ("Brightness", "Luminosité"),
    ("Cancel", "Annuler"),
    ("Canvas", "Toile"),
    ("Choose a picture", "Choisir une image"),
    ("Choose a picture first", "Choisis d'abord une image"),
    ("Choose…", "Choisir…"),
    ("Clear all", "Tout effacer"),
    ("Clock", "Horloge"),
    ("Colour", "Couleur"),
    ("Connect", "Connecter"),
    ("Connecting to {0}…", "Connexion à {0}…"),
    ("Delete all programs?", "Effacer tous les programmes ?"),
    ("Delete", "Effacer"),
    (
        "Deletes every slot of the display",
        "Efface tous les emplacements du display",
    ),
    ("Disconnect from the display", "Se déconnecter du display"),
    ("Displays in range", "Displays à portée"),
    ("Drawing", "Dessin"),
    ("Drawing kept on the display", "Dessin gardé sur le display"),
    (
        "Draw with the mouse: every pixel goes to the display right away.",
        "Dessine à la souris : chaque pixel part tout de suite sur le display.",
    ),
    ("Effect", "Effet"),
    ("Eraser", "Gomme"),
    ("Face", "Cadran"),
    ("File", "Fichier"),
    ("Fill (crop)", "Remplir (rogner)"),
    ("Fit", "Cadrage"),
    ("Font not found", "Police introuvable"),
    ("Font", "Police"),
    ("GIF encoding failed: {0}", "Encodage GIF impossible : {0}"),
    ("Give at least one slot", "Indique au moins un emplacement"),
    ("Information", "Informations"),
    ("is PipeWire running?", "PipeWire tourne-t-il ?"),
    ("Keep on the display", "Garder sur le display"),
    ("Laser", "Laser"),
    ("Listen to the computer", "Écouter l'ordinateur"),
    ("Music", "Musique"),
    ("No display connected", "Aucun display connecté"),
    ("No display found", "Aucun display trouvé"),
    ("Normal", "Normale"),
    ("No sound to listen to: {0}", "Aucun son à écouter : {0}"),
    ("Nothing to show", "Rien à afficher"),
    ("On", "Allumé"),
    ("Orientation", "Orientation"),
    ("Panel", "Panneau"),
    (
        "PNG, JPEG, WebP, BMP or animated GIF",
        "PNG, JPEG, WebP, BMP ou GIF animé",
    ),
    ("Programs deleted", "Programmes effacés"),
    ("Programs", "Programmes"),
    ("Sine wave", "Vague sinus"),
    ("Path", "Trajectoire"),
    ("Flat", "Plate"),
    ("Half turn around a drum", "Demi-tour autour d’un cylindre"),
    ("Twister", "Twister"),
    ("Depth wave", "Vague en profondeur"),
    (
        "Where the sine wave runs: flat, or along a 3D path",
        "Le chemin de la vague sinus : plate, ou en 3D",
    ),
    ("Colours", "Couleurs"),
    (
        "Colour the letters with the palette",
        "Colorer les lettres avec la palette",
    ),
    (
        "Otherwise they all take the text colour; the sine wave always uses it",
        "Sinon elles prennent toutes la couleur du texte ; la vague sinus l’utilise toujours",
    ),
    (
        "Pick a palette, or change its colours to make your own",
        "Choisis une palette, ou change ses couleurs pour créer la tienne",
    ),
    ("Custom", "Perso"),
    ("Remove the last colour", "Retirer la dernière couleur"),
    ("Add a colour", "Ajouter une couleur"),
    ("Rainbow", "Arc-en-ciel"),
    ("Fire", "Feu"),
    ("Ocean", "Océan"),
    ("Candy", "Bonbons"),
    ("Neon", "Néon"),
    ("Forest", "Forêt"),
    (
        "Text colour to second colour",
        "Couleur du texte vers la deuxième couleur",
    ),
    ("Screen", "Écran"),
    ("Scroll down", "Descend"),
    ("Scroll left", "Défile vers la gauche"),
    ("Scroll right", "Défile vers la droite"),
    ("Scroll up", "Monte"),
    ("Searching…", "Recherche…"),
    ("Search", "Rechercher"),
    ("Send as a picture", "Envoyer comme image"),
    ("Settings", "Réglages"),
    ("Show", "Afficher"),
    ("Show all", "Tout montrer"),
    ("Show the clock", "Afficher l'horloge"),
    ("Show the date", "Afficher la date"),
    (
        "Slots to cycle through (e.g. 1, 2, 3)",
        "Emplacements à faire tourner (ex. 1, 2, 3)",
    ),
    ("Snowflakes", "Flocons"),
    ("Speed", "Vitesse"),
    ("Still", "Fixe"),
    ("Stored programs", "Programmes enregistrés"),
    ("Stretch", "Étirer"),
    ("Style", "Style"),
    ("Style {0}", "Style {0}"),
    ("Text colour", "Couleur du texte"),
    ("Text", "Texte"),
    (
        "The display draws the clock itself, set to this computer's time.",
        "Le display dessine l'horloge lui-même, réglée sur l'heure de ce PC.",
    ),
    (
        "The display has no font: the text is drawn here",
        "Le display n'a pas de police : le texte est dessiné ici",
    ),
    (
        "The texts, pictures and animations stored on the display will be lost.",
        "Les textes, images et animations enregistrés sur le display seront perdus.",
    ),
    ("Tools", "Outils"),
    ("unknown", "inconnu"),
    ("Unreadable picture: {0}", "Image illisible : {0}"),
    ("Upside down (180°)", "Retournée (180°)"),
    (
        "Whatever plays on this computer drives the display's equaliser",
        "Ce que joue cet ordinateur anime l'égaliseur du display",
    ),
    (
        "😎 ❤️ ⭐ 👻 are drawn as pictures; :cool:, :heart:, :star: and :ghost: turn into them",
        "😎 ❤️ ⭐ 👻 sont dessinés en images ; :cool:, :heart:, :star: et :ghost: deviennent ces emojis",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_translation_keeps_its_placeholders() {
        for (english, translation) in FRENCH {
            for index in 0..4 {
                let placeholder = format!("{{{index}}}");
                assert_eq!(
                    english.contains(&placeholder),
                    translation.contains(&placeholder),
                    "{english}"
                );
            }
        }
    }
}
