import Foundation

// « Arrêté de la paie » (socle 49, RH4c, fiche RH-M1), miroir d'`ArretPaie.kt` : périodes, résumé des anomalies du mois,
// motif d'une anomalie, arrêt de la période. Le serveur décide de tout (droit `paie.arreter`, anomalie bloquante non
// motivée, refus de toucher à sa propre paie) ; la réouverture, le calcul, les bulletins et la DSN restent sur le web
// (D-003). Aucune rémunération. Rien n'est gardé hors ligne (données de paie).

public struct PeriodePaie: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let mois: String
    /// `ouverte` ou `arretee`.
    public let etat: String

    public init(id: String, mois: String, etat: String) {
        self.id = id
        self.mois = mois
        self.etat = etat
    }
}

public struct AnomaliePaie: Decodable, Equatable, Identifiable, Sendable {
    public let code: String
    /// `bloquante` ou `avertissement`.
    public let gravite: String
    public let salarieId: String
    public let message: String
    public let motivee: Bool
    public var id: String { "\(code):\(salarieId)" }

    public init(code: String, gravite: String, salarieId: String, message: String, motivee: Bool = false) {
        self.code = code
        self.gravite = gravite
        self.salarieId = salarieId
        self.message = message
        self.motivee = motivee
    }
}

struct MotiverAnomalieCorps: Encodable {
    let code: String
    let salarieId: String
    let motif: String
}

public extension Module {
    static let arretPaie = Module(id: "arretPaie", titre: "Arrêté de la paie", ordre: 194, symbole: "checkmark.seal")
}

public extension ApiClient {
    func paiePeriodes() async throws -> [PeriodePaie] { try await get("/paie/periodes") }

    func paieControles(_ periode: String) async throws -> [AnomaliePaie] { try await get("/paie/periodes/\(seg(periode))/controles") }

    /// Motive une anomalie (le motif est tracé) pour pouvoir arrêter.
    func paieMotiverAnomalie(_ periode: String, _ a: AnomaliePaie, motif: String, cle: String? = nil) async throws {
        let corps = MotiverAnomalieCorps(code: a.code, salarieId: a.salarieId, motif: motif.trimmingCharacters(in: .whitespacesAndNewlines))
        _ = try await envoyer("POST", "/paie/periodes/\(seg(periode))/anomalies-motivees", corps: try Self.encodeur.encode(corps), cle: cle)
    }

    /// Arrête la période (rejouable sans effet). Le serveur refuse s'il reste une anomalie bloquante non motivée.
    func paieArreter(_ periode: String, cle: String? = nil) async throws -> PeriodePaie {
        try decoder(try await envoyer("POST", "/paie/periodes/\(seg(periode))/arret", corps: Data("{}".utf8), cle: cle))
    }
}

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur décide.
public enum ArretPaie {
    public static let declaration = DeclarationModule(.arretPaie) { c in c.profil == .personnel && c.a("paie.arreter") }

    public static let aucunePeriode = "Aucune période de paie n'est ouverte."
    public static let aucuneAnomalie = "Aucune anomalie : la période peut être arrêtée."
    public static let avertissementArret =
        "Une fois la période arrêtée, les variables sont figées : plus aucune contestation ni correction. Seule la réouverture sur le web, avec un motif tracé, les libère."
    public static let aideMotif = "Expliquez pourquoi cette anomalie ne bloque pas l'arrêté (3 à 300 caractères). Le motif est tracé."
    public static let arretee = "La période est arrêtée."

    private static let mois = ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"]

    /// « décembre 2026 » depuis `AAAA-MM-JJ` ; une date illisible est rendue telle quelle.
    public static func moisEnLettres(_ iso: String) -> String {
        guard iso.count >= 7, let a = Int(iso.prefix(4)), let m = Int(iso.dropFirst(5).prefix(2)), (1...12).contains(m) else { return iso }
        return "\(mois[m - 1]) \(a)"
    }

    public static func libelleEtat(_ code: String) -> String {
        switch code {
        case "ouverte": return "Ouverte"
        case "arretee": return "Arrêtée"
        default: return "État inconnu"
        }
    }

    public static func libelleGravite(_ code: String) -> String { code == "bloquante" ? "Bloquante" : "Avertissement" }

    /// Périodes ouvertes d'abord, puis la plus récente en premier.
    public static func trier(_ l: [PeriodePaie]) -> [PeriodePaie] {
        l.sorted { a, b in
            if (a.etat == "ouverte") != (b.etat == "ouverte") { return a.etat == "ouverte" }
            return a.mois > b.mois
        }
    }

    public static func bloquantesRestantes(_ l: [AnomaliePaie]) -> Int { l.filter { $0.gravite == "bloquante" && !$0.motivee }.count }

    /// L'arrêt n'est proposé que sur une période ouverte sans anomalie bloquante non motivée ; le serveur reste juge.
    public static func arretable(_ p: PeriodePaie, _ anomalies: [AnomaliePaie]) -> Bool { p.etat == "ouverte" && bloquantesRestantes(anomalies) == 0 }

    /// « 2 anomalies bloquantes à motiver, 1 avertissement. »
    public static func resume(_ l: [AnomaliePaie]) -> String {
        if l.isEmpty { return aucuneAnomalie }
        let b = bloquantesRestantes(l)
        let w = l.filter { $0.gravite != "bloquante" }.count
        let avert = w == 1 ? "1 avertissement" : "\(w) avertissements"
        if b == 0 { return "Aucune anomalie bloquante : la période peut être arrêtée." + (w > 0 ? " (\(avert))" : "") }
        var parties = [b == 1 ? "1 anomalie bloquante à motiver" : "\(b) anomalies bloquantes à motiver"]
        if w > 0 { parties.append(avert) }
        return parties.joined(separator: ", ") + "."
    }

    public static func motifValide(_ motif: String) -> Bool {
        (3...300).contains(motif.trimmingCharacters(in: .whitespacesAndNewlines).count)
    }

    public static func intention(_ verbe: String, _ id: String) -> String { "arret-paie-\(verbe):\(id)" }
}
