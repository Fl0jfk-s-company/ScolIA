import Foundation

// Écrire un nouveau message à l'établissement : famille et élève (miroir de `MessagerieFamille.kt` et de
// `messagerie/nouveau.rs` du web). Mêmes routes : `GET /famille/enfants?pour=messagerie` puis `POST /messages/fils`.
// Le serveur choisit les destinataires et juge à l'envoi ; l'appli n'en propose aucun. L'envoi est confirmé.

public enum MessagerieFamille {
    public static let destinataires = "L'équipe de l'établissement autorisée à la messagerie."
    public static let sansEnfant = "Votre compte n'est lié à aucun élève : contactez l'établissement."
    public static let sansEleve = "Compte élève non lié : contactez l'établissement."

    /// Le personnel a son propre écran (« Écrire à une famille »).
    public static func peutEcrire(_ profil: Profil) -> Bool { profil == .famille || profil == .eleve }

    /// Même message pour la même personne concernée : même clé tant que l'issue est incertaine.
    public static func intention(_ c: NouveauFilBody) -> String { "nouveau-message:\(c.eleveId):\(c.sujet)\u{1F}\(c.message)" }

    public static func libelleEnvoye(_ r: FilOuvert) -> String {
        "Votre message est envoyé." + (r.remisePrevueLe != nil ? " Il sera remis à la fin de la plage calme." : "")
    }
}

/// Comment afficher la pièce dans l'appli ; les quatre types que la messagerie accepte.
public enum GenrePiece: Equatable, Sendable { case pdf, image, texte, autre }

public enum PiecesMessage {
    public static let illisible = "Cette pièce jointe ne peut pas être affichée ici : ouvrez-la sur le site."
    public static let introuvable = "Cette pièce jointe n'est plus disponible."

    public static func genre(_ mime: String) -> GenrePiece {
        switch mime.trimmingCharacters(in: .whitespaces).lowercased() {
        case "application/pdf": return .pdf
        case "image/jpeg", "image/png": return .image
        case "text/plain": return .texte
        default: return .autre
        }
    }

    public static func taille(_ octets: Int) -> String {
        if octets < 1024 { return "\(octets) o" }
        if octets < 1024 * 1024 { return "\((octets + 512) / 1024) Ko" }
        return "\((octets + 512 * 1024) / (1024 * 1024)) Mo"
    }

    public static func libelle(_ p: MsgPiece) -> String {
        p.tailleOctets.map { "\(p.nom) (\(taille($0)))" } ?? p.nom
    }
}

public extension ApiClient {
    /// Les enfants à propos de qui écrire : aussi celui que seule la messagerie laisse ouvert.
    func enfantsMessagerie() async throws -> [EnfantFamille] { try await get("/famille/enfants?pour=messagerie") }

    /// `GET /messages/pieces/{id}` : octets en mémoire, droits jugés par le serveur (404 neutre sinon), jamais en cache.
    func octetsPieceMessage(_ pieceId: String) async throws -> Data {
        try await envoyer("GET", "/messages/pieces/\(seg(pieceId))", corps: nil)
    }
}
