import Foundation

// Porte-monnaie de cantine (socle 25, lot P9), miroir de `PorteMonnaie.kt`. Sources : `ent-types/src/paiements_porte_monnaie.rs`,
// `ent-api/src/paiements_porte_monnaie.rs` (`GET /paiements/mon-porte-monnaie`). Un élève ne reçoit que son solde (R-P24, CF-72) ;
// la famille reçoit solde et derniers mouvements de ses enfants. Un solde bas ou négatif n'est jamais un blocage (R-F20). Recharges,
// annulations et prix du repas restent au guichet, sur le web (D-003).

public struct MouvementPm: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let numero: String
    /// `recharge`, `debit` ou `contre_passation`.
    public let nature: String
    public let montantCentimes: Int64
    public let jour: String
    public let moyen: String?
    public let annule: Bool
    public let soldeApresCentimes: Int64
    public init(id: String, numero: String = "", nature: String, montantCentimes: Int64, jour: String = "", moyen: String? = nil, annule: Bool = false, soldeApresCentimes: Int64 = 0) {
        self.id = id; self.numero = numero; self.nature = nature; self.montantCentimes = montantCentimes; self.jour = jour
        self.moyen = moyen; self.annule = annule; self.soldeApresCentimes = soldeApresCentimes
    }
    enum CodingKeys: String, CodingKey { case id, numero, nature, montantCentimes, jour, moyen, annule, soldeApresCentimes }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        numero = try c.decodeIfPresent(String.self, forKey: .numero) ?? ""
        nature = try c.decode(String.self, forKey: .nature)
        montantCentimes = try c.decode(Int64.self, forKey: .montantCentimes)
        jour = try c.decodeIfPresent(String.self, forKey: .jour) ?? ""
        moyen = try c.decodeIfPresent(String.self, forKey: .moyen)
        annule = try c.decodeIfPresent(Bool.self, forKey: .annule) ?? false
        soldeApresCentimes = try c.decodeIfPresent(Int64.self, forKey: .soldeApresCentimes) ?? 0
    }
}

public struct MonPorteMonnaie: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { eleveId }
    public let eleveId: String
    public let eleveLibelle: String
    public let soldeCentimes: Int64
    /// `ok`, `bas` ou `sous_plancher`.
    public let etat: String
    public let mouvements: [MouvementPm]
    public init(eleveId: String, eleveLibelle: String = "", soldeCentimes: Int64, etat: String = "ok", mouvements: [MouvementPm] = []) {
        self.eleveId = eleveId; self.eleveLibelle = eleveLibelle; self.soldeCentimes = soldeCentimes; self.etat = etat; self.mouvements = mouvements
    }
    enum CodingKeys: String, CodingKey { case eleveId, eleveLibelle, soldeCentimes, etat, mouvements }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        eleveId = try c.decode(String.self, forKey: .eleveId)
        eleveLibelle = try c.decodeIfPresent(String.self, forKey: .eleveLibelle) ?? ""
        soldeCentimes = try c.decode(Int64.self, forKey: .soldeCentimes)
        etat = try c.decodeIfPresent(String.self, forKey: .etat) ?? "ok"
        mouvements = try c.decodeIfPresent([MouvementPm].self, forKey: .mouvements) ?? []
    }
}

public extension Module {
    /// Porte-monnaie de cantine : élèves (leur solde) et familles.
    static let porteMonnaie = Module(id: "porte_monnaie", titre: "Porte-monnaie cantine", ordre: 107, symbole: "eurosign.circle")
}

public let declarationPorteMonnaie = DeclarationModule(.porteMonnaie) { $0.profil == .famille || $0.profil == .eleve }

/// Logique d'écran pure, miroir de `object PorteMonnaie` (Kotlin).
public enum PorteMonnaie {
    public static func libelleEtat(_ etat: String) -> String {
        switch etat {
        case "bas": return "Solde bas : pensez à recharger"
        case "sous_plancher": return "Solde négatif : à régulariser (le repas reste servi)"
        default: return "Solde suffisant"
        }
    }

    /// Une alerte (jamais une erreur bloquante) dès que le solde n'est plus « ok ».
    public static func enAlerte(_ p: MonPorteMonnaie) -> Bool { p.etat == "bas" || p.etat == "sous_plancher" }

    public static func libelleMouvement(_ m: MouvementPm) -> String {
        let base: String
        switch m.nature {
        case "recharge":
            switch m.moyen {
            case "especes": base = "Recharge (espèces)"
            case "cheque": base = "Recharge (chèque)"
            case "virement": base = "Recharge (virement)"
            case "cb": base = "Recharge (carte)"
            default: base = "Recharge"
            }
        case "debit": base = "Repas"
        case "contre_passation": base = "Annulation"
        default: base = "Mouvement"
        }
        return m.annule ? "\(base) (annulée)" : base
    }

    public static func ligne(_ m: MouvementPm) -> String {
        "\(Recus.date(m.jour)) · \(libelleMouvement(m)) · \(Recus.euros(m.montantCentimes)) · solde \(Recus.euros(m.soldeApresCentimes))"
    }

    /// Les enfants à solde bas ou négatif d'abord, puis par prénom.
    public static func ordonnes(_ l: [MonPorteMonnaie]) -> [MonPorteMonnaie] {
        l.sorted { a, b in
            let (x, y) = (enAlerte(a), enAlerte(b))
            return x != y ? x : a.eleveLibelle < b.eleveLibelle
        }
    }
}

public extension ApiClient {
    func monPorteMonnaie() async throws -> [MonPorteMonnaie] { try await get("/paiements/mon-porte-monnaie") }
}
