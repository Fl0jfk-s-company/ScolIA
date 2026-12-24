import Foundation

// Reçus et quittances de la famille (socle 25, lot P1d), miroir de `Recus.kt`. Sources : `ent-types/src/paiements_reglement.rs`
// (`RecuDto`, `LigneRecuDto`), `ent-api/src/paiements_reglement.rs` (`GET /paiements/mes-recus`). Le serveur ne renvoie que les
// pièces des comptes dont la famille est payeuse. L'encaissement, l'annulation et les chèques en série restent au guichet, sur
// le web (D-003). Aucune donnée bancaire dans ces données.

public struct LigneRecu: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { "\(rang)-\(factureId)" }
    public let rang: Int
    public let factureId: String
    public let factureNumero: String
    public let montantCentimes: Int64
    public let resteApresCentimes: Int64
    public init(rang: Int = 0, factureId: String = "", factureNumero: String = "", montantCentimes: Int64 = 0, resteApresCentimes: Int64 = 0) {
        self.rang = rang; self.factureId = factureId; self.factureNumero = factureNumero
        self.montantCentimes = montantCentimes; self.resteApresCentimes = resteApresCentimes
    }
    enum CodingKeys: String, CodingKey { case rang, factureId, factureNumero, montantCentimes, resteApresCentimes }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        rang = try c.decodeIfPresent(Int.self, forKey: .rang) ?? 0
        factureId = try c.decodeIfPresent(String.self, forKey: .factureId) ?? ""
        factureNumero = try c.decodeIfPresent(String.self, forKey: .factureNumero) ?? ""
        montantCentimes = try c.decodeIfPresent(Int64.self, forKey: .montantCentimes) ?? 0
        resteApresCentimes = try c.decodeIfPresent(Int64.self, forKey: .resteApresCentimes) ?? 0
    }
}

/// Un reçu, une quittance ou une pièce d'annulation, tel que stocké. `conforme` : l'empreinte recalculée est celle qui a été scellée.
public struct RecuFamille: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let numero: String
    /// `recu`, `quittance` ou `annulation`.
    public let nature: String
    public let montantCentimes: Int64
    public let moyen: String
    public let dateEffet: String
    public let payeurLibelle: String?
    public let reference: String?
    public let empreinte: String
    public let emisLe: String
    public let lignes: [LigneRecu]
    public let conforme: Bool
    public init(id: String, numero: String, nature: String, montantCentimes: Int64, moyen: String = "", dateEffet: String = "",
                payeurLibelle: String? = nil, reference: String? = nil, empreinte: String = "", emisLe: String = "",
                lignes: [LigneRecu] = [], conforme: Bool = true) {
        self.id = id; self.numero = numero; self.nature = nature; self.montantCentimes = montantCentimes; self.moyen = moyen
        self.dateEffet = dateEffet; self.payeurLibelle = payeurLibelle; self.reference = reference; self.empreinte = empreinte
        self.emisLe = emisLe; self.lignes = lignes; self.conforme = conforme
    }
    enum CodingKeys: String, CodingKey {
        case id, numero, nature, montantCentimes, moyen, dateEffet, payeurLibelle, reference, empreinte, emisLe, lignes, conforme
    }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        numero = try c.decode(String.self, forKey: .numero)
        nature = try c.decode(String.self, forKey: .nature)
        montantCentimes = try c.decode(Int64.self, forKey: .montantCentimes)
        moyen = try c.decodeIfPresent(String.self, forKey: .moyen) ?? ""
        dateEffet = try c.decodeIfPresent(String.self, forKey: .dateEffet) ?? ""
        payeurLibelle = try c.decodeIfPresent(String.self, forKey: .payeurLibelle)
        reference = try c.decodeIfPresent(String.self, forKey: .reference)
        empreinte = try c.decodeIfPresent(String.self, forKey: .empreinte) ?? ""
        emisLe = try c.decodeIfPresent(String.self, forKey: .emisLe) ?? ""
        lignes = try c.decodeIfPresent([LigneRecu].self, forKey: .lignes) ?? []
        conforme = try c.decodeIfPresent(Bool.self, forKey: .conforme) ?? true
    }
}

public extension Module {
    /// Reçus et quittances des paiements reçus sur les comptes de la famille. Famille seulement.
    static let recus = Module(id: "mes_recus", titre: "Mes reçus", ordre: 108, symbole: "doc.text")
}

public let declarationRecus = DeclarationModule(.recus) { $0.profil == .famille }

/// Logique d'écran pure, miroir de `object Recus` (Kotlin). Le serveur reste la référence pour toute règle.
public enum Recus {
    /// `123456` → `1 234,56 €` (espace fine insécable pour les milliers, espace insécable avant le symbole).
    public static func euros(_ centimes: Int64) -> String {
        let signe = centimes < 0 ? "-" : ""
        let abs = centimes.magnitude
        let entiers = String(abs / 100)
        var groupes = ""
        for (i, ch) in entiers.enumerated() {
            if i > 0 && (entiers.count - i) % 3 == 0 { groupes.append("\u{202F}") }
            groupes.append(ch)
        }
        let cents = String(abs % 100)
        return "\(signe)\(groupes),\(cents.count < 2 ? "0" + cents : cents)\u{00A0}€"
    }

    public static func libelleNature(_ nature: String) -> String {
        switch nature {
        case "recu": return "Reçu"
        case "quittance": return "Quittance"
        case "annulation": return "Pièce d'annulation"
        default: return "Pièce"
        }
    }

    public static func libelleMoyen(_ moyen: String) -> String {
        switch moyen {
        case "especes": return "Espèces"
        case "cheque": return "Chèque"
        case "virement": return "Virement"
        case "cb": return "Carte"
        default: return "Autre"
        }
    }

    /// `2026-09-01` → `01/09/2026` ; brut si illisible.
    public static func date(_ iso: String) -> String {
        let p = String(iso.prefix(10)).split(separator: "-", omittingEmptySubsequences: false).map(String.init)
        if p.count == 3, p.allSatisfy({ !$0.isEmpty && $0.allSatisfy(\.isNumber) }) { return "\(p[2])/\(p[1])/\(p[0])" }
        return iso
    }

    /// Titre d'une carte : `Quittance Q000012 · 80,00 €`.
    public static func titre(_ r: RecuFamille) -> String { "\(libelleNature(r.nature)) \(r.numero) · \(euros(r.montantCentimes))" }

    public static func sousTitre(_ r: RecuFamille) -> String {
        var t = "\(libelleMoyen(r.moyen)) · \(date(r.dateEffet))"
        if let p = r.payeurLibelle, !p.trimmingCharacters(in: .whitespaces).isEmpty { t += " · payé par \(p)" }
        return t
    }

    public static func libelleLigne(_ l: LigneRecu) -> String {
        "\(l.factureNumero) : \(euros(l.montantCentimes)) · reste dû \(euros(l.resteApresCentimes))"
    }

    /// Les pièces les plus récentes d'abord ; un reçu annulé garde sa pièce d'annulation à côté, jamais effacé.
    public static func ordonnes(_ l: [RecuFamille]) -> [RecuFamille] {
        l.sorted { $0.emisLe != $1.emisLe ? $0.emisLe > $1.emisLe : $0.numero > $1.numero }
    }

    public static func alerteConformite(_ r: RecuFamille) -> String? {
        r.conforme ? nil : "Le contenu de cette pièce ne correspond plus à son empreinte : signalez-le à l'établissement."
    }
}

public extension ApiClient {
    func mesRecus() async throws -> [RecuFamille] { try await get("/paiements/mes-recus") }
}
