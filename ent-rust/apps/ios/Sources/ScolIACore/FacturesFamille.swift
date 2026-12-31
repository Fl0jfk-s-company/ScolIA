import Foundation

// Mes factures, côté famille (socle 24), miroir de `FacturesFamille.kt`. Route `GET /finances/famille` : seulement les foyers
// dont la personne est payeuse. **Lecture seule** (le paiement reste sur le web), aucun cache hors ligne.

public struct FactureFamille: Decodable, Equatable, Sendable, Identifiable {
    public let id: String
    public let numero: String?
    public let typePiece: String?
    public let statut: String?
    public let libelle: String?
    public let totalCentimes: Int64?
    public let resteCentimes: Int64?
    public init(id: String, numero: String? = nil, typePiece: String? = "facture", statut: String? = "emise", libelle: String? = nil, totalCentimes: Int64? = 0, resteCentimes: Int64? = 0) {
        self.id = id; self.numero = numero; self.typePiece = typePiece; self.statut = statut; self.libelle = libelle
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

/// Année de cohabitation : solde lu dans la comptabilité, à la date indiquée.
public struct SoldeComptabilite: Decodable, Equatable, Sendable {
    public let payeur: String?
    public let au: String?
    public let montantCentimes: Int64?
    public init(payeur: String? = nil, au: String? = nil, montantCentimes: Int64? = 0) {
        self.payeur = payeur; self.au = au; self.montantCentimes = montantCentimes
    }
}

public struct CompteFamille: Decodable, Equatable, Sendable {
    public let foyer: String?
    public let soldeCentimes: Int64?
    public let creditCentimes: Int64?
    public let factures: [FactureFamille]?
    public let echeances: [EcheanceFamille]?
    public let mandats: [MandatFamille]?
    public let soldesComptabilite: [SoldeComptabilite]?
    public let foyerId: String?
    public init(foyer: String? = nil, soldeCentimes: Int64? = 0, creditCentimes: Int64? = 0, factures: [FactureFamille]? = [], echeances: [EcheanceFamille]? = [], mandats: [MandatFamille]? = [], soldesComptabilite: [SoldeComptabilite]? = [], foyerId: String? = nil) {
        self.foyer = foyer; self.soldeCentimes = soldeCentimes; self.creditCentimes = creditCentimes
        self.factures = factures; self.echeances = echeances; self.mandats = mandats
        self.soldesComptabilite = soldesComptabilite
        self.foyerId = foyerId
    }
}

public struct EspaceFinancesFamille: Decodable, Equatable, Sendable {
    public let comptes: [CompteFamille]?
    public let releves: [ReleveSimplifie]?
}

/// FAC-252 : combien payer, comment et qui appeler, en mots simples.
public struct ReleveSimplifie: Decodable, Equatable, Sendable {
    public let foyerId: String
    public let duCentimes: Int64?
    public let commentPayer: String?
    public let contact: String?
    public init(foyerId: String, duCentimes: Int64? = 0, commentPayer: String? = "", contact: String? = "") {
        self.foyerId = foyerId; self.duCentimes = duCentimes; self.commentPayer = commentPayer; self.contact = contact
    }

    /// Les lignes à afficher sous le solde ; rien à dire sur le paiement quand rien n'est dû.
    public var lignes: [String] {
        var l: [String] = []
        if (duCentimes ?? 0) > 0, let c = commentPayer, !c.isEmpty { l.append(c) }
        if let c = contact, !c.isEmpty { l.append("Une question ? \(c)") }
        return l
    }
}

/// Logique d'écran pure (testée hors iOS). Le serveur décide de tout ; l'appli affiche.
public enum FacturesFamille {
    public static let chemin = "/finances/famille"
    public static let cheminAccord = "/finances/famille/accord-credit"
    public static let mentionAvances = "Avec votre accord, une somme payée d'avance est déduite de vos prochaines factures."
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

    public static func soldeComptabilite(_ s: SoldeComptabilite) -> String {
        let m = s.montantCentimes ?? 0
        let etat = m == 0 ? "à jour" : (m > 0 ? "reste à payer \(euros(m))" : "trop-perçu \(euros(-m))")
        return "Selon la comptabilité au \(date(s.au)), \(s.payeur ?? "") : \(etat)."
    }

    public static func solde(_ c: CompteFamille) -> String {
        if (c.soldeCentimes ?? 0) > 0 { return "Reste à payer : \(euros(c.soldeCentimes ?? 0))" }
        if (c.creditCentimes ?? 0) > 0 { return "Crédit en votre faveur : \(euros(c.creditCentimes ?? 0))" }
        return "Compte à jour"
    }
}

/// `GET /finances/famille/accord-credit` : l'accord de chaque foyer pour déduire son avance d'une facture.
public struct AccordCredit: Decodable, Equatable, Identifiable {
    public let foyerId: String
    public let foyer: String
    public let donne: Bool
    /// L'établissement demande cet accord ; sinon rien n'est proposé.
    public let demande: Bool
    public var id: String { foyerId }
    public var etat: String { "\(foyer) : \(donne ? "accord donné" : "pas d'accord")" }
}

struct ChoixAccordCredit: Encodable {
    let foyerId: String
    let donne: Bool
}

public extension ApiClient {
    /// `GET /finances/famille` : mes foyers payeurs, leurs factures, échéances et mandats.
    func financesFamille() async throws -> EspaceFinancesFamille { try await get(FacturesFamille.chemin) }

    /// La pièce en PDF ; le serveur refuse celle d'un autre foyer.
    func facturePdf(_ id: String) async throws -> Data {
        try await envoyer("GET", "/facturation/factures/\(seg(id))/pdf", corps: nil)
    }

    func mesAccordsCredit() async throws -> [AccordCredit] { try await get(FacturesFamille.cheminAccord) }

    func choisirAccordCredit(_ foyerId: String, donne: Bool, cle: String? = nil) async throws {
        let corps = try Self.encodeur.encode(ChoixAccordCredit(foyerId: foyerId, donne: donne))
        _ = try await envoyer("POST", FacturesFamille.cheminAccord, corps: corps, cle: cle)
    }
}

extension Module {
    /// Mes factures (socle 24), pour les familles.
    public static let factures = Module(id: "factures", titre: "Mes factures", ordre: 198, symbole: "eurosign.circle")
}

extension DeclarationModule {
    public static let factures = DeclarationModule(.factures) { $0.profil == .famille }
}
