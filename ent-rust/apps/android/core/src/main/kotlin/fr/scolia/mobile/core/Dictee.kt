package fr.scolia.mobile.core

// ---------- Dictée de l'assistant (socle 30, CH9) ----------
// La dictée se fait **sur l'appareil** : reconnaissance vocale locale seulement, aucun son n'est envoyé (ni au serveur de l'ENT, ni à un
// service de reconnaissance en ligne). Si l'appareil n'offre pas la reconnaissance locale, le bouton n'apparaît pas : on ne bascule
// jamais sur la reconnaissance en ligne. Seul le texte reconnu atterrit dans le champ, que la personne relit avant tout envoi.
// Cette logique pure (assemblage du texte, libellés) est testée hors Android.

object Dictee {
    const val MENTION = "La dictée se fait sur votre appareil : le son n'est jamais envoyé. Relisez le texte avant de continuer."
    const val INDISPONIBLE = "La dictée sur l'appareil n'est pas disponible ici : écrivez votre texte."
    const val PERMISSION_REFUSEE = "Le micro n'est pas autorisé : autorisez-le dans les réglages pour dicter."
    const val EN_COURS = "J'écoute…"

    private fun net(s: String) = s.replace("\r\n", "\n").replace('\r', '\n').trim()

    /** Ajoute le texte dicté à la suite du texte déjà saisi, séparé par un seul espace ; un texte dicté vide ne change rien. */
    fun ajouter(base: String, dicte: String): String {
        val d = net(dicte)
        if (d.isEmpty()) return base
        val b = base.trimEnd()
        return if (b.isEmpty()) d else "$b $d"
    }

    /** Pendant l'écoute, le texte partiel s'affiche sans modifier le champ : il ne s'y ajoute qu'à la fin. */
    fun apercu(base: String, partiel: String): String = ajouter(base, partiel)
}
