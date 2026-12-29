package fr.scolia.mobile.core

// ---------- Notifications push : ce que montre et ce que fait un toucher ----------
// Le serveur (`ent-db/src/notifications.rs`, `donnees_ouverture_push`) n'envoie aux téléphones qu'un texte neutre et un
// nom d'écran (`cible`). Aucun nom, aucune note, aucun montant : un téléphone verrouillé ou posé sur une table ne révèle
// rien. Le détail se lit dans l'appli, après déverrouillage.

object OuverturePush {
    /** Clé de la donnée portée par le push (FCM `data`, APNs `scolia`). */
    const val CLE = "cible"
    const val TITRE = "Message de l'établissement"
    const val TEXTE = "Nouveau message — ouvrez ScolIA pour le lire."

    /** Écran à ouvrir : la messagerie pour un message, les fils de classe pour les leurs, sinon la liste de mes notifications. Toute autre valeur est ignorée. */
    fun module(cible: String?): Module = when (cible?.trim()) {
        "messagerie" -> Module.MESSAGERIE
        "fils_classe" -> FilsClasse.MODULE
        else -> MODULE_NOTIFICATIONS
    }

    /** Écran réellement disponible pour cette personne (la messagerie peut ne pas lui être ouverte). */
    fun moduleDans(cible: String?, disponibles: List<Module>): Module? {
        val voulu = module(cible)
        return disponibles.firstOrNull { it.name == voulu.name } ?: disponibles.firstOrNull { it.name == MODULE_NOTIFICATIONS.name }
    }
}
