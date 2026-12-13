import Foundation

// Assistant, documents de l'établissement (socle 30, lot CH7b côté serveur, CH9 côté appli), miroir de `Assistant.kt`.
// Sources : `ent-api/src/ia.rs` (`POST /ia/documents/question`, `POST /ia/documents/rechercher`), `ent-types/src/ia.rs`.
// Personnel seulement (droit `ia.utiliser` à la portée de l'établissement) tant que l'AIPD n'ouvre pas les familles et les
// élèves ; **le serveur juge**. L'assistant ne répond qu'à partir des documents publiés pour la personne : les sources sont
// toujours montrées et, sans source, aucune réponse n'est inventée. Rien n'est gardé (ni cache hors ligne, ni historique) ;
// la mention « assistant automatique » est toujours visible (art. 50 du règlement européen sur l'IA).

public struct QuestionDocumentBody: Encodable, Equatable, Sendable {
    public let question: String
}

public struct SourceDocument: Decodable, Equatable, Sendable, Identifiable {
    public let id: String
    public let titre: String
    public let extrait: String
    public init(id: String, titre: String, extrait: String = "") { self.id = id; self.titre = titre; self.extrait = extrait }
    enum CodingKeys: String, CodingKey { case id, titre, extrait }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        titre = try c.decode(String.self, forKey: .titre)
        extrait = try c.decodeIfPresent(String.self, forKey: .extrait) ?? ""
    }
}

/// `reponse` est absente quand le modèle n'a pas été appelé (recherche seule, rien trouvé, modèle coupé).
public struct ReponseDocument: Decodable, Equatable, Sendable {
    public let reponse: String?
    public let sources: [SourceDocument]
    public let mention: String
    public init(reponse: String? = nil, sources: [SourceDocument] = [], mention: String = Assistant.mentionParDefaut) {
        self.reponse = reponse; self.sources = sources; self.mention = mention
    }
    enum CodingKeys: String, CodingKey { case reponse, sources, mention }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        reponse = try c.decodeIfPresent(String.self, forKey: .reponse)
        sources = try c.decodeIfPresent([SourceDocument].self, forKey: .sources) ?? []
        mention = try c.decodeIfPresent(String.self, forKey: .mention) ?? Assistant.mentionParDefaut
    }
}

public enum Assistant {
    /// Aucune lecture ni écriture ne passe par le cache hors ligne.
    public static let prefixeChemins = "/ia/"

    public static let maxQuestion = 500

    public static let mentionParDefaut = "Vous échangez avec un assistant automatique. Vérifiez toujours ce qu'il vous répond avant de l'utiliser."
    public static let aucuneSource = "Aucun document publié pour vous ne répond à cette question. L'assistant n'invente pas de réponse : adressez-vous à l'établissement."
    public static let sourcesSeules = "Voici les documents qui correspondent à votre recherche."

    public static func net(_ s: String) -> String {
        s.replacingOccurrences(of: "\r\n", with: "\n").replacingOccurrences(of: "\r", with: "\n").trimmingCharacters(in: .whitespacesAndNewlines)
    }

    public static func erreur(_ question: String) -> String? {
        let q = net(question)
        if q.isEmpty { return "Posez votre question en quelques mots." }
        if q.unicodeScalars.count > maxQuestion { return "Question de \(maxQuestion) caractères au plus." }
        return nil
    }

    public static func corps(_ question: String) -> QuestionDocumentBody { QuestionDocumentBody(question: net(question)) }

    /// Ce que l'écran affiche d'abord : la réponse de l'assistant, sinon l'explication (rien trouvé ou sources seules).
    public static func texteReponse(_ r: ReponseDocument) -> String {
        if let t = r.reponse?.trimmingCharacters(in: .whitespacesAndNewlines), !t.isEmpty { return t }
        return r.sources.isEmpty ? aucuneSource : sourcesSeules
    }

    public static func mention(_ r: ReponseDocument) -> String { r.mention.isEmpty ? mentionParDefaut : r.mention }

    /// Titre et court extrait de chaque source, en texte.
    public static func lignesSource(_ s: SourceDocument) -> (String, String) {
        (s.titre.trimmingCharacters(in: .whitespacesAndNewlines), s.extrait.trimmingCharacters(in: .whitespacesAndNewlines))
    }

    public static func resume(_ r: ReponseDocument) -> String {
        switch r.sources.count {
        case 0: return "Aucun document ne correspond."
        case 1: return "1 document trouvé."
        default: return "\(r.sources.count) documents trouvés."
        }
    }
}

public extension ApiClient {
    /// `POST /ia/documents/question` : l'assistant répond à partir des seuls documents publiés pour la personne.
    func questionDocuments(_ corps: QuestionDocumentBody) async throws -> ReponseDocument {
        try decoder(try await envoyer("POST", "/ia/documents/question", corps: try Self.encodeur.encode(corps), cle: nil))
    }

    /// `POST /ia/documents/rechercher` : recherche seule, sans modèle (servie même modèle coupé).
    func rechercherDocuments(_ corps: QuestionDocumentBody) async throws -> ReponseDocument {
        try decoder(try await envoyer("POST", "/ia/documents/rechercher", corps: try Self.encodeur.encode(corps), cle: nil))
    }
}

// MARK: - Module (registre)

extension Module {
    /// Assistant (socle 30) : questions sur les documents de l'établissement. Personnel autorisé à utiliser l'assistant.
    public static let assistant = Module(id: "assistant", titre: "Assistant", ordre: 230, symbole: "sparkles")
}

extension DeclarationModule {
    public static let assistant = DeclarationModule(.assistant) { $0.profil == .personnel && $0.aEtablissement("ia.utiliser") }
}
