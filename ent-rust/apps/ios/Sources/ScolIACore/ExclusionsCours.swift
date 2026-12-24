import Foundation

// MARK: Discipline (socle 13, lot D11) : élèves exclus de cours, arrivée à la vie scolaire (DIS-146)
// Miroir de `ExclusionsCours.kt`. La vie scolaire voit tout le jour ; un professeur ne voit que ses exclusions (jugé par le
// serveur). Le motif n'est jamais servi. Un élève exclu qui n'arrive pas est le cas redouté : en premier. Lecture directe.

public struct ExclusionCours: Codable, Equatable, Identifiable, Sendable {
    public let punitionId: String
    public let numero: String
    public let eleveId: String
    public let eleveNom: String
    public let classe: String?
    public let excluLe: String
    /// `seul`, `delegue` ou `adulte`.
    public let accompagnePar: String
    public let arriveeLe: String?
    public let rapportRendu: Bool
    public let travail: String?
    public var id: String { punitionId }
    public init(punitionId: String, numero: String, eleveId: String, eleveNom: String, classe: String? = nil, excluLe: String, accompagnePar: String, arriveeLe: String? = nil, rapportRendu: Bool = false, travail: String? = nil) {
        self.punitionId = punitionId; self.numero = numero; self.eleveId = eleveId; self.eleveNom = eleveNom; self.classe = classe
        self.excluLe = excluLe; self.accompagnePar = accompagnePar; self.arriveeLe = arriveeLe; self.rapportRendu = rapportRendu; self.travail = travail
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        punitionId = try c.decode(String.self, forKey: .punitionId)
        numero = try c.decode(String.self, forKey: .numero)
        eleveId = try c.decode(String.self, forKey: .eleveId)
        eleveNom = try c.decode(String.self, forKey: .eleveNom)
        classe = try c.decodeIfPresent(String.self, forKey: .classe)
        excluLe = try c.decode(String.self, forKey: .excluLe)
        accompagnePar = try c.decode(String.self, forKey: .accompagnePar)
        arriveeLe = try c.decodeIfPresent(String.self, forKey: .arriveeLe)
        rapportRendu = try c.decodeIfPresent(Bool.self, forKey: .rapportRendu) ?? false
        travail = try c.decodeIfPresent(String.self, forKey: .travail)
    }
}

public extension Module {
    static let exclusionsCours = Module(id: "exclusionsCours", titre: "Exclus de cours", ordre: 127, symbole: "person.badge.clock")
}

public enum ExclusionsCours {
    /// Vie scolaire : confirme l'arrivée (`discipline.retenues.gerer` ou `localisation.poser`).
    public static let declaration = DeclarationModule(.exclusionsCours, priorite: 14) { c in
        c.profil == .personnel && (c.a("discipline.retenues.gerer") || c.a("localisation.poser"))
    }

    public static func libelleAccompagnement(_ a: String) -> String {
        switch a {
        case "seul": return "Seul"
        case "delegue": return "Accompagné d'un délégué"
        case "adulte": return "Accompagné d'un adulte"
        default: return a
        }
    }

    public static func heure(_ iso: String, fuseau: TimeZone = .current) -> String { EnvoiInfirmerie.heure(iso, fuseau: fuseau) }

    public static func statut(_ e: ExclusionCours) -> String {
        if let a = e.arriveeLe { return "Arrivé à \(heure(a))" }
        return "Pas encore arrivé (exclu à \(heure(e.excluLe)))"
    }

    public static func detail(_ e: ExclusionCours) -> String {
        var s = libelleAccompagnement(e.accompagnePar)
        if e.rapportRendu { s += " · rapport rendu" }
        if let t = e.travail, !t.trimmingCharacters(in: .whitespaces).isEmpty { s += " · Travail : \(t)" }
        return s
    }

    /// Les élèves pas encore arrivés d'abord (le plus ancien en premier), puis les arrivés.
    public static func ordonner(_ l: [ExclusionCours]) -> [ExclusionCours] {
        l.sorted {
            let a = ($0.arriveeLe != nil ? 1 : 0, $0.excluLe, $0.punitionId)
            let b = ($1.arriveeLe != nil ? 1 : 0, $1.excluLe, $1.punitionId)
            return a < b
        }
    }

    public static func enAttente(_ l: [ExclusionCours]) -> Int { l.filter { $0.arriveeLe == nil }.count }

    public static func resume(_ l: [ExclusionCours]) -> String {
        if l.isEmpty { return "Aucun élève exclu de cours aujourd'hui." }
        switch enAttente(l) {
        case 0: return "Tous les élèves exclus sont arrivés."
        case 1: return "1 élève exclu n'est pas encore arrivé."
        case let n: return "\(n) élèves exclus ne sont pas encore arrivés."
        }
    }

    public static func question(_ nom: String) -> String { "Confirmer l'arrivée de \(nom) à la vie scolaire ?" }
    public static let messageCoupure = "La connexion a échoué : l'arrivée n'est peut-être pas enregistrée. Actualisez la liste avant de recommencer."
    public static func intention(_ punitionId: String) -> String { "exclusion-arrivee:\(punitionId)" }
}

public extension ApiClient {
    func exclusionsDuJour(_ jour: String) async throws -> [ExclusionCours] { try await get("/discipline/exclusions?jour=\(q(jour))") }

    func confirmerArriveeExclusion(_ punitionId: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/discipline/exclusions/\(seg(punitionId))/arrivee", corps: Data("{}".utf8), cle: cle)
    }
}
