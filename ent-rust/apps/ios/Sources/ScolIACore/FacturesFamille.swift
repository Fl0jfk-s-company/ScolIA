import Foundation

// Mes factures, côté famille (socle 24), miroir de `FacturesFamille.kt`. Route `GET /finances/famille` : seulement les foyers
// dont la personne est payeuse. **Lecture seule** (le paiement reste sur le web), aucun cache hors ligne.

public struct FactureFamille: Decodable, Equatable, Sendable, Identifiable {
    public let id: String
    public let numero: String?
    public let typePiece: String?
    public let statut: String?
    public let libelle: String?
    public let anneeScolaire: String?
    public let totalCentimes: Int64?
    public let resteCentimes: Int64?
    public init(id: String, numero: String? = nil, typePiece: String? = "facture", statut: String? = "emise", libelle: String? = nil, anneeScolaire: String? = nil, totalCentimes: Int64? = 0, resteCentimes: Int64? = 0) {
        self.anneeScolaire = anneeScolaire; self.id = id; self.numero = numero; self.typePiece = typePiece; self.statut = statut; self.libelle = libelle
        self.totalCentimes = totalCentimes; self.resteCentimes = resteCentimes
    }
}

public struct EcheanceBrute: Decodable, Equatable, Sendable {
    public let libelle: String?
    public let dateEcheance: String?
    public let montantCentimes: Int64?
    public let couvertCentimes: Int64?
    public let etat: String?
    public let prelevement: String?
}

public struct EcheanceFamille: Decodable, Equatable, Sendable {
    public let factureNumero: String?
    public let echeance: EcheanceBrute
}

public struct MandatFamille: Decodable, Equatable, Sendable {
    public let rum: String?
    public let ibanMasque: String?
    public let titulaire: String?
}

/// Un encaissement du foyer (socle 25, P10) : montants seulement, jamais d'IBAN.
public struct PaiementFamille: Decodable, Equatable, Sendable, Identifiable {
    public let id: String
    public let date: String?
    public let factureNumero: String?
    public let libelle: String?
    public let moyen: String?
    public let montantCentimes: Int64?
}

public struct PaiementsFamille: Decodable, Equatable, Sendable {
    public let foyerId: String?
    public let totalCentimes: Int64?
    public let paiements: [PaiementFamille]?
}

public struct CompteFamille: Decodable, Equatable, Sendable {
    public let foyerId: String?
    public let foyer: String?
    public let soldeCentimes: Int64?
    public let creditCentimes: Int64?
    public let factures: [FactureFamille]?
    public let echeances: [EcheanceFamille]?
    public let mandats: [MandatFamille]?
    public init(foyerId: String? = nil, foyer: String? = nil, soldeCentimes: Int64? = 0, creditCentimes: Int64? = 0, factures: [FactureFamille]? = [], echeances: [EcheanceFamille]? = [], mandats: [MandatFamille]? = []) {
        self.foyerId = foyerId; self.foyer = foyer; self.soldeCentimes = soldeCentimes; self.creditCentimes = creditCentimes
        self.factures = factures; self.echeances = echeances; self.mandats = mandats
    }
}

public struct EspaceFinancesFamille: Decodable, Equatable, Sendable {
    public let comptes: [CompteFamille]?
}

/// Logique d'écran pure (testée hors iOS). Le serveur décide de tout ; l'appli affiche.
public enum FacturesFamille {
    public static let chemin = "/finances/famille"
    public static let mentionWeb = "Le paiement et le choix du mode de règlement se font sur le web ; pour une question, contactez le secrétariat."

    /// `1 234,50 €`.
    public static func euros(_ centimes: Int64) -> String {
        let a = centimes < 0 ? -centimes : centimes
        var entier = String(a / 100)
        var groupes: [String] = []
        while entier.count > 3 { groupes.insert(String(entier.suffix(3)), at: 0); entier = String(entier.dropLast(3)) }
        groupes.insert(entier, at: 0)
        let cts = a % 100
        return (centimes < 0 ? "-" : "") + groupes.joined(separator: " ") + "," + (cts < 10 ? "0" : "") + String(cts) + " €"
    }

    public static func libelleStatut(_ f: FactureFamille) -> String {
        switch (f.typePiece ?? "facture", f.statut ?? "") {
        case ("avoir", "emise"): return "Avoir émis"
        case ("avoir", "soldee"): return "Avoir imputé"
        case ("facture", "emise"): return "À régler"
        case ("facture", "soldee"): return "Soldée"
        default: return "En préparation"
        }
    }

    public static func libelleEcheance(_ etat: String?) -> String {
        switch etat { case "payee": return "Payée"; case "en_retard": return "En retard"; default: return "À venir" }
    }

    public static func libellePrelevement(_ p: String?) -> String? {
        switch p {
        case "prevu": return "Prélèvement prévu"
        case "exporte": return "Transmis à la banque"
        case "execute": return "Encaissé"
        case "rejete": return "Prélèvement rejeté"
        default: return nil
        }
    }

    /// `05/03/2026` depuis `2026-03-05`.
    public static func date(_ iso: String?) -> String {
        let p = (iso ?? "").split(separator: "-")
        return p.count == 3 ? "\(p[2])/\(p[1])/\(p[0])" : (iso ?? "")
    }

    /// Les pièces hors brouillon, numéro décroissant.
    public static func visibles(_ l: [FactureFamille]) -> [FactureFamille] {
        l.filter { $0.statut != "brouillon" }.sorted { ($0.numero ?? "") > ($1.numero ?? "") }
    }

    public static func detailFacture(_ f: FactureFamille) -> String {
        var r = libelleStatut(f)
        if (f.typePiece ?? "facture") == "facture" { r += " · reste \(euros(f.resteCentimes ?? 0)) sur \(euros(f.totalCentimes ?? 0))" } else { r += " · \(euros(f.totalCentimes ?? 0))" }
        return r
    }

    public static func detailEcheance(_ e: EcheanceFamille) -> String {
        var r = [libelleEcheance(e.echeance.etat), "\(euros((e.echeance.montantCentimes ?? 0) - (e.echeance.couvertCentimes ?? 0))) à régler"]
        if let p = libellePrelevement(e.echeance.prelevement) { r.append(p) }
        return r.joined(separator: " · ")
    }

    /// Prochaines échéances non payées, par date, 5 au plus.
    public static func prochaines(_ c: CompteFamille) -> [EcheanceFamille] {
        Array((c.echeances ?? []).filter { $0.echeance.etat != "payee" }.sorted { ($0.echeance.dateEcheance ?? "") < ($1.echeance.dateEcheance ?? "") }.prefix(5))
    }

    /// Années scolaires « AAAA-AAAA » des pièces émises du compte, la plus récente d'abord, sans doublon.
    public static func anneesProposees(_ c: CompteFamille) -> [String] {
        let valides = (c.factures ?? []).filter { $0.statut != "brouillon" }.compactMap { $0.anneeScolaire }.filter { periode($0) != nil }
        return Array(Set(valides)).sorted(by: >)
    }

    /// Période d'une année scolaire : du 1er septembre au 31 août (`nil` si l'année est mal formée).
    public static func periode(_ annee: String) -> (du: String, au: String)? {
        let p = annee.split(separator: "-")
        guard p.count == 2, p[0].count == 4, p[1].count == 4, let a = Int(p[0]), let b = Int(p[1]), b == a + 1 else { return nil }
        return ("\(a)-09-01", "\(b)-08-31")
    }

    /// `GET /finances/famille/paiements?foyer_id=…&du=…&au=…` (le serveur refuse tout autre foyer que les siens).
    public static func cheminPaiements(foyerId: String, du: String, au: String) -> String {
        "/finances/famille/paiements?foyer_id=\(foyerId)&du=\(du)&au=\(au)"
    }

    public static func libelleMoyen(_ m: String?) -> String {
        switch m {
        case "especes": return "Espèces"
        case "cheque": return "Chèque"
        case "virement": return "Virement"
        case "cb": return "Carte bancaire"
        case "prelevement": return "Prélèvement"
        default: return "Autre moyen"
        }
    }

    public static func detailPaiement(_ p: PaiementFamille) -> String { "\(libelleMoyen(p.moyen)) · \(p.libelle ?? "")" }

    public static func solde(_ c: CompteFamille) -> String {
        if (c.soldeCentimes ?? 0) > 0 { return "Reste à payer : \(euros(c.soldeCentimes ?? 0))" }
        if (c.creditCentimes ?? 0) > 0 { return "Crédit en votre faveur : \(euros(c.creditCentimes ?? 0))" }
        return "Compte à jour"
    }
}

public extension ApiClient {
    /// `GET /finances/famille` : mes foyers payeurs, leurs factures, échéances et mandats.
    func financesFamille() async throws -> EspaceFinancesFamille { try await get(FacturesFamille.chemin) }

    /// Paiements reçus d'un foyer sur une année scolaire (reçus, socle 25 P10).
    func paiementsFamille(foyerId: String, annee: String) async throws -> PaiementsFamille {
        guard let p = FacturesFamille.periode(annee) else { throw URLError(.badURL) }
        return try await get(FacturesFamille.cheminPaiements(foyerId: foyerId, du: p.du, au: p.au))
    }
}

extension Module {
    /// Mes factures (socle 24) : lecture seule, pour les familles.
    public static let factures = Module(id: "factures", titre: "Mes factures", ordre: 198, symbole: "eurosign.circle")
}

extension DeclarationModule {
    public static let factures = DeclarationModule(.factures) { $0.profil == .famille }
}
