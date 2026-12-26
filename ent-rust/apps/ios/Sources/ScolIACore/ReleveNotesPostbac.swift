import Foundation

// ---------- Relevé de notes post-bac (BTS, CPGE), PDF par période de notes (socle 51) ----------
// Source : `ent-api/src/postbac_bts.rs` (`GET /postbac/eleves/{id}/releve-notes/{periode}/pdf`). Le serveur juge le droit (étudiant,
// responsable d'un mineur, `postbac.credits`) et répond « introuvable » sinon. Le PDF reste en mémoire, jamais en cache hors ligne.

public enum ReleveNotesPostbac {
    public static func pdf(_ eleveId: String, _ periodeId: String) -> String { "/postbac/eleves/\(eleveId)/releve-notes/\(periodeId)/pdf" }
    public static let messagePdfIllisible = "Le relevé de notes n'a pas pu être affiché."
}

public extension ApiClient {
    /// `GET /postbac/eleves/{id}/releve-notes/{periode}/pdf` : octets du PDF, en mémoire seulement.
    func releveNotesPostbacPdf(_ eleveId: String, _ periodeId: String) async throws -> Data {
        try await envoyer("GET", "/postbac/eleves/\(seg(eleveId))/releve-notes/\(seg(periodeId))/pdf", corps: nil)
    }
}
