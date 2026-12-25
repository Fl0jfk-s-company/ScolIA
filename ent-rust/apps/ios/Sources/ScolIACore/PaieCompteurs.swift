import Foundation

// « Mes congés et mon contrat » (socle 49, RH2a/RH3a, fiche RH-M1), miroir de `PaieCompteurs.kt` : mes soldes de congés et
// de repos et mes contrats, en lecture seule. Le serveur ne rend que ceux du salarié connecté ; aucune rémunération.
// Poser un congé = « Mes absences ». Rien n'est gardé hors ligne (données de paie).

public struct MonSolde: Decodable, Equatable, Identifiable, Sendable {
    public let code: String
    public let libelle: String
    /// `jours` ou `heures`.
    public let unite: String
    public let soldeMilli: Int64
    public var id: String { code }

    public init(code: String, libelle: String, unite: String, soldeMilli: Int64) {
        self.code = code
        self.libelle = libelle
        self.unite = unite
        self.soldeMilli = soldeMilli
    }
}

public struct MonContratRh: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    /// `cdi`, `cdd`, `alternance`, `vacation` ou `autre`.
    public let typeContrat: String
    public let du: String
    public let au: String?
    /// `prepare`, `signe`, `en_cours`, `rompu`, `termine` ou `annule`.
    public let etat: String
    public let quotiteEffectiveBps: Int
    public let essaiFin: String?
    public let finLe: String?

    enum CodingKeys: String, CodingKey { case id, typeContrat, du, au, etat, quotiteEffectiveBps, essaiFin, finLe }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        typeContrat = try c.decode(String.self, forKey: .typeContrat)
        du = try c.decode(String.self, forKey: .du)
        au = try c.decodeIfPresent(String.self, forKey: .au)
        etat = try c.decode(String.self, forKey: .etat)
        quotiteEffectiveBps = try c.decodeIfPresent(Int.self, forKey: .quotiteEffectiveBps) ?? 10000
        essaiFin = try c.decodeIfPresent(String.self, forKey: .essaiFin)
        finLe = try c.decodeIfPresent(String.self, forKey: .finLe)
    }

    public init(id: String, typeContrat: String, du: String, au: String? = nil, etat: String, quotiteEffectiveBps: Int = 10000, finLe: String? = nil) {
        self.id = id
        self.typeContrat = typeContrat
        self.du = du
        self.au = au
        self.etat = etat
        self.quotiteEffectiveBps = quotiteEffectiveBps
        self.essaiFin = nil
        self.finLe = finLe
    }
}

public extension Module {
    static let paieCompteurs = Module(id: "paieCompteurs", titre: "Congés et contrat", ordre: 193, symbole: "list.bullet")
}

public extension ApiClient {
    func paieMesSoldes() async throws -> [MonSolde] { try await get("/rh/compteurs/moi") }

    func paieMesContrats() async throws -> [MonContratRh] { try await get("/rh/mes-contrats") }
}

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur décide.
public enum PaieCompteurs {
    public static let declaration = DeclarationModule(.paieCompteurs) { c in c.profil == .personnel }

    public static let aucunSolde = "Aucun compteur de congés n'est ouvert à votre nom."
    public static let aucunContrat = "Aucun contrat n'est enregistré à votre nom."
    public static let aideConge = "Pour poser un congé ou une absence, ouvrez « Mes absences »."

    /// « 12,5 jours », « 1 jour », « -2 heures » : les millièmes du serveur, sans zéro inutile.
    public static func solde(_ s: MonSolde) -> String {
        let signe = s.soldeMilli < 0 ? "-" : ""
        let a = abs(s.soldeMilli)
        let entier = a / 1000
        var dec = String(a % 1000)
        dec = String(repeating: "0", count: 3 - dec.count) + dec
        while dec.hasSuffix("0") { dec.removeLast() }
        let nombre = dec.isEmpty ? "\(entier)" : "\(entier),\(dec)"
        let pluriel = a > 1000
        let mot: String
        switch s.unite {
        case "jours": mot = pluriel ? "jours" : "jour"
        case "heures": mot = pluriel ? "heures" : "heure"
        default: mot = s.unite
        }
        return "\(signe)\(nombre) \(mot)"
    }

    public static func libelleType(_ code: String) -> String {
        switch code {
        case "cdi": return "CDI"
        case "cdd": return "CDD"
        case "alternance": return "Alternance"
        case "vacation": return "Vacation"
        default: return "Contrat"
        }
    }

    public static func libelleEtat(_ code: String) -> String {
        switch code {
        case "prepare": return "En préparation"
        case "signe": return "Signé"
        case "en_cours": return "En cours"
        case "rompu": return "Rompu"
        case "termine": return "Terminé"
        case "annule": return "Annulé"
        default: return "État inconnu"
        }
    }

    public static func jour(_ iso: String) -> String {
        iso.count >= 10 ? "\(iso.dropFirst(8).prefix(2))/\(iso.dropFirst(5).prefix(2))/\(iso.prefix(4))" : iso
    }

    /// « 80 % » depuis des points de base (10 000 = 100 %) ; « 87,5 % » sinon.
    public static func quotite(_ bps: Int) -> String {
        if bps % 100 == 0 { return "\(bps / 100) %" }
        return String(format: "%.1f", Double(bps) / 100.0).replacingOccurrences(of: ".", with: ",") + " %"
    }

    /// « Du 01/09/2026 au 30/06/2027 · 80 % » ; sans fin pour un CDI.
    public static func periode(_ c: MonContratRh) -> String {
        let fin = c.finLe ?? c.au
        let du = "Du \(jour(c.du))"
        return (fin.map { "\(du) au \(jour($0))" } ?? "\(du), sans date de fin") + " · \(quotite(c.quotiteEffectiveBps))"
    }

    /// Les contrats à montrer : tout sauf les annulés, le plus récent d'abord.
    public static func visibles(_ l: [MonContratRh]) -> [MonContratRh] {
        l.filter { $0.etat != "annule" }.sorted { $0.du > $1.du }
    }
}
