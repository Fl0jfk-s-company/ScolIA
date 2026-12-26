import Foundation

// « Réviser une note » (socle 21, V7, élève et famille), miroir de `RevisionsNotes.kt` : demander la révision d'une note
// publiée par un message tracé au professeur, suivre la réponse, retirer une demande restée ouverte. Mêmes routes que le web :
// `GET /eva/v7/eleves/{id}/revisions`, `POST /eva/v7/revisions`, `POST /eva/v7/revisions/{id}/retirer`
// (`ent-types/src/evaluations_v7.rs` : `RevisionDto`, `DemanderRevisionBody`). Le serveur juge tout (lien parent-enfant,
// droit « voir les notes », note publiée, une demande ouverte par évaluation, longueur). Rien en cache hors ligne.

/// Une demande de révision vue par son auteur (`etat` : `ouverte`, `repondue`, `retiree`).
public struct RevisionNote: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let eleveId: String
    public let evaluationId: String
    public let evaluationTitre: String
    public let matiereLibelle: String
    public let message: String
    public let etat: String
    public let creeLe: String
    public let reponse: String?
    public let repondueLe: String?
    public init(id: String, eleveId: String, evaluationId: String, evaluationTitre: String, matiereLibelle: String,
                message: String, etat: String, creeLe: String, reponse: String? = nil, repondueLe: String? = nil) {
        self.id = id; self.eleveId = eleveId; self.evaluationId = evaluationId; self.evaluationTitre = evaluationTitre
        self.matiereLibelle = matiereLibelle; self.message = message; self.etat = etat; self.creeLe = creeLe
        self.reponse = reponse; self.repondueLe = repondueLe
    }
}

public struct RevisionSaisie: Encodable, Equatable, Sendable {
    public let eleveId: String
    public let evaluationId: String
    public let message: String
    public init(eleveId: String, evaluationId: String, message: String) {
        self.eleveId = eleveId; self.evaluationId = evaluationId; self.message = message
    }
}

/// Une évaluation dont la révision peut être demandée (le serveur l'a marquée `revision_possible`).
public struct EvaluationRevisable: Equatable, Identifiable, Sendable {
    public var id: String { evaluationId }
    public let evaluationId: String
    public let titre: String
    public let matiere: String
    public let dateEval: String
}

public extension Module {
    static let revisionsNotes = Module(id: "revisionsNotes", titre: "Réviser une note", ordre: 152, symbole: "pencil.and.list.clipboard")
}

public extension ApiClient {
    func revisionsEleve(_ eleveId: String) async throws -> [RevisionNote] { try await get("/eva/v7/eleves/\(seg(eleveId))/revisions") }

    /// `cle` : clé d'idempotence de l'intention, rejouée en cas de doute (une seule demande est créée).
    func demanderRevision(_ corps: RevisionSaisie, cle: String? = nil) async throws -> RevisionNote {
        try decoder(try await envoyer("POST", "/eva/v7/revisions", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func retirerRevision(_ id: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/eva/v7/revisions/\(seg(id))/retirer", corps: Data("{}".utf8), cle: cle)
    }
}

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur décide.
public enum RevisionsNotes {
    /// L'élève et la famille ; le serveur refuse l'enfant sans droit aux notes.
    public static let declaration = DeclarationModule(.revisionsNotes) { $0.profil == .eleve || $0.profil == .famille }

    /// Bornes du message, rappelées à l'écran ; le serveur reste juge (3 à 1 000 caractères).
    public static let messageMin = 3
    public static let messageMax = 1000

    public static let demandee = "Votre demande est envoyée au professeur."
    public static let retiree = "La demande est retirée."
    public static let aucune = "Aucune demande de révision."
    public static let aucunePossible = "Aucune note ne peut être soumise à révision pour le moment."

    /// Message nettoyé, ou `nil` s'il est trop court ou trop long (pour griser le bouton, sans remplacer le contrôle serveur).
    public static func message(_ texte: String) -> String? {
        let t = texte.trimmingCharacters(in: .whitespacesAndNewlines)
        return (messageMin...messageMax).contains(t.count) ? t : nil
    }

    public static func libelleEtat(_ etat: String) -> String {
        switch etat {
        case "ouverte": return "En attente de réponse"
        case "repondue": return "Réponse reçue"
        case "retiree": return "Demande retirée"
        default: return "Demande"
        }
    }

    /// Seule une demande encore ouverte peut être retirée.
    public static func retirable(_ r: RevisionNote) -> Bool { r.etat == "ouverte" }

    /// Les demandes ouvertes d'abord, puis les plus récentes (dates ISO) ; ordre stable.
    public static func trier(_ l: [RevisionNote]) -> [RevisionNote] {
        l.sorted { a, b in
            if retirable(a) != retirable(b) { return retirable(a) }
            if a.creeLe != b.creeLe { return a.creeLe > b.creeLe }
            return a.id < b.id
        }
    }

    /// Évaluations proposables : `revision_possible` côté serveur et aucune demande déjà ouverte pour elles.
    public static func demandables(_ releve: ReleveV7, _ revisions: [RevisionNote]) -> [EvaluationRevisable] {
        let ouvertes = Set(revisions.filter(retirable).map(\.evaluationId))
        return releve.matieres.flatMap { m in
            m.resultats.filter { $0.revisionPossible && !ouvertes.contains($0.evaluationId) }
                .map { EvaluationRevisable(evaluationId: $0.evaluationId, titre: $0.titre, matiere: m.matiereLibelle, dateEval: $0.dateEval) }
        }
    }

    public static func intention(_ verbe: String, _ cle: String) -> String { "revisions-notes-\(verbe):\(cle)" }

    /// Le message fait partie de l'intention : le corriger après un échec réseau est une autre demande (autre clé).
    public static func intentionDemander(_ s: RevisionSaisie) -> String { familleDemander(s) + s.message }

    public static func familleDemander(_ s: RevisionSaisie) -> String { intention("demander", "\(s.eleveId):\(s.evaluationId):") }
}
