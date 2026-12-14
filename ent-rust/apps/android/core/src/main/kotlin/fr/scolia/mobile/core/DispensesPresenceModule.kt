package fr.scolia.mobile.core

import fr.scolia.mobile.core.Profil.FAMILLE

/** Dispenses de présence (socle 12, AS8) : lecture par la famille des dispenses décidées pour ses enfants (jamais une inaptitude). */
object DispensesPresenceModule {
    val DISPENSES_PRESENCE = Module("DISPENSES_PRESENCE", "Dispenses de présence", 137, "valide")

    val declaration: DeclarationModule = declarer(DISPENSES_PRESENCE, 12) { c -> c.profil == FAMILLE }
}
