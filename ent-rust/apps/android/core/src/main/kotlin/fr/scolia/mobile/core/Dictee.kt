package fr.scolia.mobile.core

/**
 * Dictée d'une demande à l'assistant (socle 30, AST-102) : reconnaissance **sur l'appareil seulement**, aucun son n'est envoyé ;
 * le texte reconnu s'ajoute à la saisie et reste modifiable avant tout envoi.
 */
object Dictee {
    const val BOUTON = "Dicter"
    const val ARRETER = "Arrêter la dictée"
    const val REFUS = "Sans accès au micro, la dictée n'est pas possible. Vous pouvez écrire."
    const val RIEN = "Rien n'a été reconnu. Réessayez ou écrivez."

    fun ajouter(saisie: String, dicte: String, max: Int): String {
        val d = dicte.trim()
        if (d.isEmpty()) return saisie
        val base = saisie.trimEnd()
        return (if (base.isEmpty()) d else "$base $d").take(max)
    }
}
