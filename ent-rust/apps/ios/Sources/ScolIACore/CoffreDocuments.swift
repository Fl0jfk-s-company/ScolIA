import Foundation

// Coffre de documents de la famille (socle 7, lots D4 et D12 ; MQ-199, MB8c), miroir de `CoffreDocuments.kt`.
// Sources : `ent-types/src/documents_coffre.rs` (`LigneCoffreDto`), `ent-api/src/documents_coffre.rs`
// (`GET /documents/coffre`, `GET /documents/coffre/{mise_a_disposition_id}/fichier`). Le serveur relit à chaque appel le
// lien avec l'enfant, la sensibilité et l'état du document (« introuvable » sinon). **Ouvrir un document pose l'accusé de
// première ouverture** : l'ouverture ne se fait que sur un geste explicite. Le PDF reste en mémoire (aucune copie durable,
// aucun partage) ; jamais en cache hors ligne.

public struct LigneCoffre: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { miseADispositionId }
    public let miseADispositionId: String
    public let documentId: String
    public let natureCode: String
    public let titre: String
    public let numeroAffiche: String?
    public let eleveId: String?
    public let sensibilite: String
    public let depuis: String
    public let premiereOuvertureLe: String?
    public let numeroVersion: Int
    public init(miseADispositionId: String, documentId: String, natureCode: String = "", titre: String, numeroAffiche: String? = nil, eleveId: String? = nil, sensibilite: String = "", depuis: String, premiereOuvertureLe: String? = nil, numeroVersion: Int = 1) {
        self.miseADispositionId = miseADispositionId; self.documentId = documentId; self.natureCode = natureCode; self.titre = titre
        self.numeroAffiche = numeroAffiche; self.eleveId = eleveId; self.sensibilite = sensibilite; self.depuis = depuis
        self.premiereOuvertureLe = premiereOuvertureLe; self.numeroVersion = numeroVersion
    }
    enum CodingKeys: String, CodingKey {
        case miseADispositionId, documentId, natureCode, titre, numeroAffiche, eleveId, sensibilite, depuis, premiereOuvertureLe, numeroVersion
    }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        miseADispositionId = try c.decode(String.self, forKey: .miseADispositionId)
        documentId = try c.decode(String.self, forKey: .documentId)
        natureCode = try c.decodeIfPresent(String.self, forKey: .natureCode) ?? ""
        titre = try c.decode(String.self, forKey: .titre)
        numeroAffiche = try c.decodeIfPresent(String.self, forKey: .numeroAffiche)
        eleveId = try c.decodeIfPresent(String.self, forKey: .eleveId)
        sensibilite = try c.decodeIfPresent(String.self, forKey: .sensibilite) ?? ""
        depuis = try c.decode(String.self, forKey: .depuis)
        premiereOuvertureLe = try c.decodeIfPresent(String.self, forKey: .premiereOuvertureLe)
        numeroVersion = try c.decodeIfPresent(Int.self, forKey: .numeroVersion) ?? 1
    }
}

public enum CoffreDocuments {
    /// Aucune lecture ni ouverture ne doit passer par le cache hors ligne.
    public static let prefixeChemins = "/documents/"
    public static let mentionOuverture = "L'ouverture d'un document est enregistrée : l'établissement sait qu'il a été consulté."
    public static let messageIllisible = "Ce document ne peut pas être affiché sur le téléphone. Ouvrez-le depuis le site de l'établissement."

    /// Un PDF commence par `%PDF-` ; tout autre contenu n'est pas affiché.
    public static func estPdf(_ d: Data) -> Bool { d.count > 5 && d.prefix(5) == Data("%PDF-".utf8) }

    public static func nonOuvert(_ l: LigneCoffre) -> Bool { l.premiereOuvertureLe == nil }
    public static func aOuvrir(_ l: [LigneCoffre]) -> Int { l.filter(nonOuvert).count }

    /// Nouveaux d'abord, puis du plus récent au plus ancien.
    public static func ordonner(_ l: [LigneCoffre]) -> [LigneCoffre] {
        l.sorted { a, b in
            if nonOuvert(a) != nonOuvert(b) { return nonOuvert(a) }
            return a.depuis > b.depuis
        }
    }

    public static func titre(_ l: LigneCoffre) -> String {
        let t = l.titre.trimmingCharacters(in: .whitespaces).isEmpty ? "Document" : l.titre
        if let n = l.numeroAffiche, !n.trimmingCharacters(in: .whitespaces).isEmpty { return "\(t) (n° \(n))" }
        return t
    }

    public static func detail(_ l: LigneCoffre, fuseau: TimeZone = .current) -> String {
        let t = Individu.dateHeure(l.depuis, fuseau: fuseau)
        let recu = "Reçu le " + (t.components(separatedBy: " à").first ?? t)
        return nonOuvert(l) ? "Nouveau · \(recu)" : recu
    }

    /// Prénom de l'enfant concerné, s'il est connu ; un document qui ne parle d'aucun élève n'a pas d'étiquette.
    public static func enfant(_ l: LigneCoffre, _ enfants: [EnfantFamille]) -> String? {
        guard let id = l.eleveId else { return nil }
        return enfants.first { $0.id == id }?.prenom
    }
}

public extension ApiClient {
    func coffre() async throws -> [LigneCoffre] { try await get("/documents/coffre") }

    /// Octets du PDF d'une mise à disposition. À n'appeler que sur un geste explicite (accusé de première ouverture).
    func ouvrirDocument(_ miseADispositionId: String) async throws -> Data {
        try await envoyer("GET", "/documents/coffre/\(seg(miseADispositionId))/fichier", corps: nil)
    }
}

// MARK: - Module (registre)

extension Module {
    /// Coffre de documents (socle 7) : bulletins, attestations, documents reçus de l'établissement, en lecture. Famille seulement.
    public static let documents = Module(id: "documents", titre: "Documents", ordre: 215, symbole: "doc.richtext")
}

extension DeclarationModule {
    public static let documents = DeclarationModule(.documents) { $0.profil == .famille }
}
