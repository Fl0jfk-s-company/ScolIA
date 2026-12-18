package fr.scolia.mobile.core

import fr.scolia.mobile.core.Profil.FAMILLE

/** Dossier d'assiduité (socle 12, AS9b) : lecture par la famille du suivi ouvert par la vie scolaire (entretiens, engagements). */
object DossierAssiduiteModule {
    val DOSSIER_ASSIDUITE = Module("DOSSIER_ASSIDUITE", "Dossier d'assiduité", 135, "valide")

    val declaration: DeclarationModule = declarer(DOSSIER_ASSIDUITE, 12) { c -> c.profil == FAMILLE }
}
