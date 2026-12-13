package fr.scolia.mobile.core

import fr.scolia.mobile.core.Profil.PERSONNEL

/** Retards et billets d'entrée (socle 12, AS7a) : proposé au personnel qui peut localiser un élève (vie scolaire, accueil). */
object RetardsModule {
    val RETARDS = Module("RETARDS", "Retards", 125, "retards")

    val declaration: DeclarationModule = declarer(RETARDS, 11) { c -> c.profil == PERSONNEL && c.a("localisation.poser") }
}
