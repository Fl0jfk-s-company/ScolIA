package fr.scolia.mobile.core

// ---------- Relevé de notes post-bac (BTS, CPGE), PDF par période de notes (socle 51) ----------
// Source : `ent-api/src/postbac_bts.rs` (`GET /postbac/eleves/{id}/releve-notes/{periode}/pdf`). Le serveur juge le droit (étudiant,
// responsable d'un mineur, `postbac.credits`) et répond « introuvable » sinon. Le PDF reste en mémoire, jamais en cache hors ligne.

object ReleveNotesPostbac {
    fun pdf(eleveId: String, periodeId: String) = "/postbac/eleves/${ApiClient.seg(eleveId)}/releve-notes/${ApiClient.seg(periodeId)}/pdf"

    const val MESSAGE_PDF_ILLISIBLE = "Le relevé de notes n'a pas pu être affiché."
}

/** `GET /postbac/eleves/{id}/releve-notes/{periode}/pdf` : octets du PDF, en mémoire seulement. */
suspend fun ApiClient.releveNotesPostbacPdf(eleveId: String, periodeId: String): ByteArray =
    getOctets(ReleveNotesPostbac.pdf(eleveId, periodeId))
