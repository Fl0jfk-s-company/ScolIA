import Foundation

// Violation de données ouverte et son horloge (socle 27, §18.3), vue de la direction, miroir de `ViolationsOuvertes.kt`.
// Route `GET /rgpd/violations` (droit `violations.gerer`). Lecture seule, jamais hors ligne.

public struct ViolationOuverte: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let reference: String
    public let intitule: String
    public let connueLe: String
    public let echeanceCnilLe: String
    public let heuresRestantes: Int
    public let enRetard: Bool
    public let risque: String?
    public let notifieeCnilLe: String?
    public let nonNotifiee: Bool
    public let personnesNombre: Int?
    public let closeLe: String?

    enum CodingKeys: String, CodingKey {
        case id, reference, intitule, connueLe, echeanceCnilLe, heuresRestantes, enRetard, risque, notifieeCnilLe, nonNotifiee,
             personnesNombre, closeLe
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        reference = try c.decode(String.self, forKey: .reference)
        intitule = try c.decode(String.self, forKey: .intitule)
        connueLe = try c.decode(String.self, forKey: .connueLe)
        echeanceCnilLe = try c.decode(String.self, forKey: .echeanceCnilLe)
        heuresRestantes = try c.decodeIfPresent(Int.self, forKey: .heuresRestantes) ?? 0
        enRetard = try c.decodeIfPresent(Bool.self, forKey: .enRetard) ?? false
        risque = try c.decodeIfPresent(String.self, forKey: .risque)
        notifieeCnilLe = try c.decodeIfPresent(String.self, forKey: .notifieeCnilLe)
        nonNotifiee = try c.decodeIfPresent(Bool.self, forKey: .nonNotifiee) ?? false
        personnesNombre = try c.decodeIfPresent(Int.self, forKey: .personnesNombre)
        closeLe = try c.decodeIfPresent(String.self, forKey: .closeLe)
    }
}

public extension ApiClient {
    func violationsOuvertes() async throws -> [ViolationOuverte] { try await get("/rgpd/violations") }
}

public extension Module {
    static let violationsOuvertes = Module(id: "violationsOuvertes", titre: "Violations de données", ordre: 226, symbole: "exclamationmark.shield")
}

public enum ViolationsOuvertes {
    public static let declaration = DeclarationModule(.violationsOuvertes) {
        $0.profil != .famille && $0.profil != .eleve && $0.a("violations.gerer")
    }

    public static let aucune = "Aucune violation ouverte."
    public static let mention = "La qualification, la décision sur le risque et la notification à la CNIL se font sur le web."

    private static func moment(_ iso: String) -> String { HorlogeParis.format(iso, "dd/MM 'à' HH:mm") ?? iso }

    /// Ouvertes d'abord par urgence : ce qui attend la CNIL (échéance la plus proche), puis le reste.
    public static func ouvertes(_ l: [ViolationOuverte]) -> [ViolationOuverte] {
        l.filter { $0.closeLe == nil }.sorted { a, b in
            let fa = a.notifieeCnilLe != nil || a.nonNotifiee, fb = b.notifieeCnilLe != nil || b.nonNotifiee
            return fa != fb ? !fa : a.echeanceCnilLe < b.echeanceCnilLe
        }
    }

    public static func titre(_ v: ViolationOuverte) -> String { "\(v.reference) · \(v.intitule)" }

    /// L'horloge des 72 heures, ou ce qui l'a arrêtée.
    public static func horloge(_ v: ViolationOuverte) -> String {
        if let n = v.notifieeCnilLe { return "Notifiée à la CNIL le \(moment(n))" }
        if v.nonNotifiee { return "Décision de ne pas notifier la CNIL" }
        if v.enRetard { return "Délai de 72 h dépassé (échéance le \(moment(v.echeanceCnilLe)))" }
        return "Reste \(v.heuresRestantes) h : notifier avant le \(moment(v.echeanceCnilLe))"
    }

    public static func urgent(_ v: ViolationOuverte) -> Bool {
        v.notifieeCnilLe == nil && !v.nonNotifiee && (v.enRetard || v.heuresRestantes <= 24)
    }

    public static func detail(_ v: ViolationOuverte) -> String {
        var p = ["connue le \(moment(v.connueLe))"]
        if let r = v.risque { p.append("risque \(r)") }
        if let n = v.personnesNombre { p.append("\(n) personne(s) concernée(s)") }
        return p.joined(separator: " · ")
    }
}
