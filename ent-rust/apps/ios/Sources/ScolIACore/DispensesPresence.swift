import Foundation

// MARK: Dispenses de présence vues par la famille (socle 12, lot AS8)
// Miroir de `DispensesPresence.kt`. Sources : `ent-db/src/assiduite_as8.rs` (`DispenseVue`), route
// `GET /assiduite/dispenses/famille?eleve_id=`. Lecture seule : une dispense de présence est une décision de l'établissement
// (jamais une inaptitude médicale : aucune donnée de santé ici). La demande d'une dispense se fait sur le web (D-003).

public struct DispensePresenceFamille: Codable, Equatable, Sendable {
    public let id: String
    public let eleveId: String
    public let portee: String?
    public let cible: String?
    public let debut: String?
    public let fin: String?
    public let presenceRequise: Bool?
    public let intitule: String?
    public let origine: String?
    public let etat: String?

    public init(id: String, eleveId: String, portee: String? = "", cible: String? = nil, debut: String? = "", fin: String? = "",
                presenceRequise: Bool? = false, intitule: String? = nil, origine: String? = "decision", etat: String? = "active") {
        self.id = id; self.eleveId = eleveId; self.portee = portee; self.cible = cible; self.debut = debut; self.fin = fin
        self.presenceRequise = presenceRequise; self.intitule = intitule; self.origine = origine; self.etat = etat
    }
}

/// Logique d'écran pure (testée hors iOS).
public enum DispensesPresence {
    public static let messageVide = "Aucune dispense de présence n'est en cours ou prévue."
    public static let rappel = "Une dispense de présence est une décision de l'établissement. Elle n'a rien à voir avec un certificat médical d'inaptitude."

    /// « 2026-10-05 » → « 05/10/2026 » ; une date illisible est rendue telle quelle.
    public static func date(_ iso: String) -> String {
        let p = iso.prefix(10).split(separator: "-")
        guard p.count == 3, p[0].count == 4, p[1].count == 2, p[2].count == 2,
              p.allSatisfy({ $0.allSatisfy(\.isNumber) }), iso.prefix(10).count == 10 else { return iso }
        return "\(p[2])/\(p[1])/\(p[0])"
    }

    public static func periode(_ d: DispensePresenceFamille) -> String {
        let (a, b) = (d.debut ?? "", d.fin ?? "")
        return a == b ? "le \(date(a))" : "du \(date(a)) au \(date(b))"
    }

    public static func presence(_ d: DispensePresenceFamille) -> String {
        (d.presenceRequise ?? false) ? "présent en cours, dispensé de pratique" : "dispensé de venir : l'absence n'est pas comptée"
    }

    public static func etat(_ d: DispensePresenceFamille) -> String {
        switch d.etat ?? "" { case "active": return "en cours"; case "close": return "terminée"; default: return "annulée" }
    }

    /// « Piscine du jeudi · EPS · du 14/12/2026 au 28/01/2027 : dispensé de venir… (en cours) ».
    public static func ligne(_ d: DispensePresenceFamille) -> String {
        let quoi = [d.intitule, d.cible].compactMap { $0 }.filter { !$0.trimmingCharacters(in: .whitespaces).isEmpty }.joined(separator: " · ")
        return "\(quoi.isEmpty ? "Dispense" : quoi) · \(periode(d)) : \(presence(d)) (\(etat(d)))"
    }

    /// En cours d'abord, puis la plus récente.
    public static func tri(_ l: [DispensePresenceFamille]) -> [DispensePresenceFamille] {
        l.sorted { a, b in
            let (ea, eb) = (a.etat != "active", b.etat != "active")
            return ea != eb ? !ea : (a.debut ?? "") > (b.debut ?? "")
        }
    }
}

public extension ApiClient {
    func dispensesPresenceFamille(_ eleveId: String) async throws -> [DispensePresenceFamille] {
        try await get("/assiduite/dispenses/famille?eleve_id=\(seg(eleveId))")
    }
}
