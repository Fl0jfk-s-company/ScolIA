import Foundation

// Photo de facture (socle 48, lot CG20 ; fiche CG-M1, tranche « dépôt »), miroir de `PhotoFacture.kt`. Le mobile ne fait que
// déposer : la lecture, la validation et la comptabilisation restent sur le web. Le serveur décide de tout (droit
// `factures_fournisseurs.deposer`, type réel du fichier, antivirus, doublon). La photo est réduite et réencodée sur l'appareil
// (sans métadonnées), jamais gardée hors ligne.

public struct PieceDeposee: Decodable, Equatable, Sendable {
    public let id: String
    public let numero: String
    /// `quarantaine`, `a_lire`, `a_valider`, `validee`, `classee`, `rejetee`.
    public let etat: String
    public let alertes: Int
}

public struct DeposerPieceMobileBody: Equatable, Sendable {
    public let nom: String
    public let contenuBase64: String
    public var typePiece: String

    public init(nom: String, contenuBase64: String, typePiece: String = "facture") {
        self.nom = nom
        self.contenuBase64 = contenuBase64
        self.typePiece = typePiece
    }
}

public extension Module {
    static let photoFacture = Module(id: "photoFacture", titre: "Photo de facture", ordre: 158, symbole: "camera")
}

public extension ApiClient {
    func deposerPieceFacture(_ corps: DeposerPieceMobileBody, cle: String? = nil) async throws -> PieceDeposee {
        try await post("/comptabilite/pieces",
                       ["nom": corps.nom, "contenu_base64": corps.contenuBase64, "canal": "mobile", "type_piece": corps.typePiece],
                       cle: cle)
    }
}

/// Logique d'écran pure (testée hors iOS).
public enum PhotoFacture {
    public static let prefixeChemins = "/comptabilite/pieces"
    /// Plus grand côté d'une photo envoyée, et taille maximale acceptée par l'appli (le serveur a sa propre limite).
    public static let coteMax = 2500
    public static let octetsMax = 8 * 1024 * 1024

    public static let declaration = DeclarationModule(.photoFacture) { c in
        c.profil == .personnel && (c.a("factures_fournisseurs.deposer") || c.a("factures_fournisseurs.gerer"))
    }

    /// Les seuls types que le serveur accepte ; un ticket de note de frais passe par le module « Notes de frais » (R-CG54).
    public static let types: [(code: String, libelle: String)] = [
        ("facture", "Facture"), ("releve", "Relevé"), ("autre", "Autre pièce"),
    ]

    public static func nom(_ horodatage: String) -> String { "photo-\(horodatage).jpg" }

    /// `nil` si la photo est vide ou trop lourde : rien n'est envoyé.
    public static func corps(nom: String, octets: Data, typePiece: String) -> DeposerPieceMobileBody? {
        guard !octets.isEmpty, octets.count <= octetsMax, types.contains(where: { $0.code == typePiece }) else { return nil }
        return DeposerPieceMobileBody(nom: nom, contenuBase64: octets.base64EncodedString(), typePiece: typePiece)
    }

    /// Une même photo renvoyée après une coupure garde la même intention, donc la même clé d'idempotence.
    public static func intention(_ corps: DeposerPieceMobileBody) -> String {
        "piece:\(corps.typePiece):\(corps.contenuBase64.hashValue)"
    }

    public static func message(_ p: PieceDeposee) -> String {
        p.etat == "quarantaine"
            ? "Fichier mis en quarantaine (\(p.numero)) : il ne sera pas lu."
            : "Pièce \(p.numero) déposée. La lecture et la validation se font sur le web."
    }
}
