import Foundation

public extension Module {
    /// Prélèvements SEPA (socle 25, P2 et P3) : mes mandats, signature par passkey, annonces avant prélèvement. Famille seulement.
    static let prelevements = Module(id: "prelevements", titre: "Prélèvements", ordre: 111, symbole: "eurosign.circle")
}

public let declarationPrelevements = DeclarationModule(.prelevements) { $0.profil == .famille }

// Prélèvements SEPA de la famille (socle 25, P2 mandats, P3a pré-notifications), miroir de `Prelevements.kt`. Sources :
// `ent-types/src/paiements_mandats.rs` et `paiements_prelevements.rs`. Le serveur décide tout (payeur seul, signature,
// droits). L'IBAN complet n'est jamais reçu : seul le masque l'est. Création d'un mandat, avenant, lots et créancier
// restent sur le web (D-003).

public struct Mandat: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let rum: String
    /// `en_attente_signature`, `en_attente_controle`, `actif`, `suspendu`, `revoke`, `caduc`, `remplace`.
    public let statut: String
    /// `historique`, `electronique` ou `papier`.
    public let origine: String
    public let version: Int
    public let ibanMasque: String
    public let titulaire: String
    public let avenantEnAttente: Bool
    public let neSertPlus: Bool
    public let aResigner: Bool
    public let motif: String?
    public init(id: String, rum: String = "", statut: String = "", origine: String = "", version: Int = 1, ibanMasque: String = "",
                titulaire: String = "", avenantEnAttente: Bool = false, neSertPlus: Bool = false, aResigner: Bool = false, motif: String? = nil) {
        self.id = id; self.rum = rum; self.statut = statut; self.origine = origine; self.version = version; self.ibanMasque = ibanMasque
        self.titulaire = titulaire; self.avenantEnAttente = avenantEnAttente; self.neSertPlus = neSertPlus; self.aResigner = aResigner; self.motif = motif
    }
    enum CodingKeys: String, CodingKey { case id, rum, statut, origine, version, ibanMasque, titulaire, avenantEnAttente, neSertPlus, aResigner, motif }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        rum = try c.decodeIfPresent(String.self, forKey: .rum) ?? ""
        statut = try c.decodeIfPresent(String.self, forKey: .statut) ?? ""
        origine = try c.decodeIfPresent(String.self, forKey: .origine) ?? ""
        version = try c.decodeIfPresent(Int.self, forKey: .version) ?? 1
        ibanMasque = try c.decodeIfPresent(String.self, forKey: .ibanMasque) ?? ""
        titulaire = try c.decodeIfPresent(String.self, forKey: .titulaire) ?? ""
        avenantEnAttente = try c.decodeIfPresent(Bool.self, forKey: .avenantEnAttente) ?? false
        neSertPlus = try c.decodeIfPresent(Bool.self, forKey: .neSertPlus) ?? false
        aResigner = try c.decodeIfPresent(Bool.self, forKey: .aResigner) ?? false
        motif = try c.decodeIfPresent(String.self, forKey: .motif)
    }
}

/// Défi de signature : options WebAuthn (JSON opaque, décodé tel quel) et texte exact lu avant de signer.
public struct DefiMandat: Decodable, Equatable, Sendable {
    public let defiId: String
    public let options: JSONValue
    public let texte: String
    public let texteSha256: String
    enum CodingKeys: String, CodingKey { case defiId = "defi_id", options, texte, texteSha256 = "texte_sha256" }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        defiId = try c.decode(String.self, forKey: .defiId)
        options = try c.decode(JSONValue.self, forKey: .options)
        texte = try c.decodeIfPresent(String.self, forKey: .texte) ?? ""
        texteSha256 = try c.decodeIfPresent(String.self, forKey: .texteSha256) ?? ""
    }
}

public struct EcheanceAnnoncee: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { "\(factureNumero)|\(libelle)|\(datePrevue)|\(montantCentimes)" }
    public let factureNumero: String
    public let libelle: String
    public let montantCentimes: Int64
    public let datePrevue: String
    public init(factureNumero: String = "", libelle: String = "", montantCentimes: Int64 = 0, datePrevue: String = "") {
        self.factureNumero = factureNumero; self.libelle = libelle; self.montantCentimes = montantCentimes; self.datePrevue = datePrevue
    }
    enum CodingKeys: String, CodingKey { case factureNumero, libelle, montantCentimes, datePrevue }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        factureNumero = try c.decodeIfPresent(String.self, forKey: .factureNumero) ?? ""
        libelle = try c.decodeIfPresent(String.self, forKey: .libelle) ?? ""
        montantCentimes = try c.decodeIfPresent(Int64.self, forKey: .montantCentimes) ?? 0
        datePrevue = try c.decodeIfPresent(String.self, forKey: .datePrevue) ?? ""
    }
}

public struct Prenotification: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let foyer: String
    public let rum: String
    /// `annuelle` ou `specifique`.
    public let nature: String
    public let echeances: [EcheanceAnnoncee]
    public let remiseProuveeLe: String?
    public let annuleeLe: String?
    /// `a_remettre`, `remise_prouvee`, `annulee`.
    public let statut: String
    public init(id: String, foyer: String = "", rum: String = "", nature: String = "", echeances: [EcheanceAnnoncee] = [],
                remiseProuveeLe: String? = nil, annuleeLe: String? = nil, statut: String = "") {
        self.id = id; self.foyer = foyer; self.rum = rum; self.nature = nature; self.echeances = echeances
        self.remiseProuveeLe = remiseProuveeLe; self.annuleeLe = annuleeLe; self.statut = statut
    }
    enum CodingKeys: String, CodingKey { case id, foyer, rum, nature, echeances, remiseProuveeLe, annuleeLe, statut }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        foyer = try c.decodeIfPresent(String.self, forKey: .foyer) ?? ""
        rum = try c.decodeIfPresent(String.self, forKey: .rum) ?? ""
        nature = try c.decodeIfPresent(String.self, forKey: .nature) ?? ""
        echeances = try c.decodeIfPresent([EcheanceAnnoncee].self, forKey: .echeances) ?? []
        remiseProuveeLe = try c.decodeIfPresent(String.self, forKey: .remiseProuveeLe)
        annuleeLe = try c.decodeIfPresent(String.self, forKey: .annuleeLe)
        statut = try c.decodeIfPresent(String.self, forKey: .statut) ?? ""
    }
}

/// Incident de prélèvement (socle 25, P4) : ce qui s'est passé, pourquoi, et la suite. Ni IBAN ni motif interne.
public struct IncidentPrelevement: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let numero: Int64
    /// `reject`, `return`, `refund`, `reversal`, `revocation`.
    public let nature: String
    public let montantCentimes: Int64
    public let dateReglement: String
    public let libelleMotif: String
    public let explication: String
    /// `representation`, `paiement_manuel`, `echeance_rouverte`.
    public let suite: String
    public let mandatSuspendu: Bool
    public init(id: String, numero: Int64 = 0, nature: String = "", montantCentimes: Int64 = 0, dateReglement: String = "", libelleMotif: String = "",
                explication: String = "", suite: String = "", mandatSuspendu: Bool = false) {
        self.id = id; self.numero = numero; self.nature = nature; self.montantCentimes = montantCentimes; self.dateReglement = dateReglement
        self.libelleMotif = libelleMotif; self.explication = explication; self.suite = suite; self.mandatSuspendu = mandatSuspendu
    }
    enum CodingKeys: String, CodingKey { case id, numero, nature = "typeRtransaction", montantCentimes, dateReglement, libelleMotif, explication, suite, mandatSuspendu }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        numero = try c.decodeIfPresent(Int64.self, forKey: .numero) ?? 0
        nature = try c.decodeIfPresent(String.self, forKey: .nature) ?? ""
        montantCentimes = try c.decodeIfPresent(Int64.self, forKey: .montantCentimes) ?? 0
        dateReglement = try c.decodeIfPresent(String.self, forKey: .dateReglement) ?? ""
        libelleMotif = try c.decodeIfPresent(String.self, forKey: .libelleMotif) ?? ""
        explication = try c.decodeIfPresent(String.self, forKey: .explication) ?? ""
        suite = try c.decodeIfPresent(String.self, forKey: .suite) ?? ""
        mandatSuspendu = try c.decodeIfPresent(Bool.self, forKey: .mandatSuspendu) ?? false
    }
}

/// Remboursement d'un crédit vu par la famille (socle 25, P7) : montant, mode, où en est la demande.
public struct RemboursementCredit: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let montantCentimes: Int64
    /// `virement` ou `cheque`.
    public let mode: String
    /// `a_valider`, `attente_seconde_validation`, `valide`, `remis`, `execute`, `rejete`, `annule`.
    public let statut: String
    public let executeLe: String?
    public init(id: String, montantCentimes: Int64 = 0, mode: String = "", statut: String = "", executeLe: String? = nil) {
        self.id = id; self.montantCentimes = montantCentimes; self.mode = mode; self.statut = statut; self.executeLe = executeLe
    }
    enum CodingKeys: String, CodingKey { case id, montantCentimes, mode, statut, executeLe }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        montantCentimes = try c.decodeIfPresent(Int64.self, forKey: .montantCentimes) ?? 0
        mode = try c.decodeIfPresent(String.self, forKey: .mode) ?? ""
        statut = try c.decodeIfPresent(String.self, forKey: .statut) ?? ""
        executeLe = try c.decodeIfPresent(String.self, forKey: .executeLe)
    }
}

/// Crédit d'un foyer dont l'utilisateur est payeur (socle 25, P7). IBAN masqué ; jamais de motif interne.
public struct CreditFamille: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let foyer: String
    public let libelleOrigine: String
    public let resteCentimes: Int64
    public let ibanMasque: String?
    public let remboursements: [RemboursementCredit]
    public init(id: String, foyer: String = "", libelleOrigine: String = "", resteCentimes: Int64 = 0, ibanMasque: String? = nil, remboursements: [RemboursementCredit] = []) {
        self.id = id; self.foyer = foyer; self.libelleOrigine = libelleOrigine; self.resteCentimes = resteCentimes
        self.ibanMasque = ibanMasque; self.remboursements = remboursements
    }
    enum CodingKeys: String, CodingKey { case id, foyer, libelleOrigine, resteCentimes, ibanMasque, remboursements }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        foyer = try c.decodeIfPresent(String.self, forKey: .foyer) ?? ""
        libelleOrigine = try c.decodeIfPresent(String.self, forKey: .libelleOrigine) ?? ""
        resteCentimes = try c.decodeIfPresent(Int64.self, forKey: .resteCentimes) ?? 0
        ibanMasque = try c.decodeIfPresent(String.self, forKey: .ibanMasque)
        remboursements = try c.decodeIfPresent([RemboursementCredit].self, forKey: .remboursements) ?? []
    }
}

/// Mensualité d'un plan de paiement vu par la famille (socle 25, P6b).
public struct EcheancePlan: Decodable, Equatable, Identifiable, Sendable {
    public var id: Int { rang }
    public let rang: Int
    public let dateEcheance: String
    public let montantCentimes: Int64
    public let manqueeLe: String?
    public init(rang: Int, dateEcheance: String = "", montantCentimes: Int64 = 0, manqueeLe: String? = nil) {
        self.rang = rang; self.dateEcheance = dateEcheance; self.montantCentimes = montantCentimes; self.manqueeLe = manqueeLe
    }
    enum CodingKeys: String, CodingKey { case rang, dateEcheance, montantCentimes, manqueeLe }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        rang = try c.decodeIfPresent(Int.self, forKey: .rang) ?? 0
        dateEcheance = try c.decodeIfPresent(String.self, forKey: .dateEcheance) ?? ""
        montantCentimes = try c.decodeIfPresent(Int64.self, forKey: .montantCentimes) ?? 0
        manqueeLe = try c.decodeIfPresent(String.self, forKey: .manqueeLe)
    }
}

/// Plan de paiement d'un foyer dont l'utilisateur est payeur (socle 25, P6b). Lecture seule : la signature se fait sur le site web.
public struct PlanFamille: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let foyer: String
    /// `demande`, `propose`, `actif`, `revocation_proposee`, `termine`, `revoque`, `refuse`.
    public let statut: String
    public let totalCentimes: Int64
    public let nbEcheances: Int
    public let echeances: [EcheancePlan]
    public init(id: String, foyer: String = "", statut: String = "", totalCentimes: Int64 = 0, nbEcheances: Int = 0, echeances: [EcheancePlan] = []) {
        self.id = id; self.foyer = foyer; self.statut = statut; self.totalCentimes = totalCentimes
        self.nbEcheances = nbEcheances; self.echeances = echeances
    }
    enum CodingKeys: String, CodingKey { case id, foyer, statut, totalCentimes, nbEcheances, echeances }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        foyer = try c.decodeIfPresent(String.self, forKey: .foyer) ?? ""
        statut = try c.decodeIfPresent(String.self, forKey: .statut) ?? ""
        totalCentimes = try c.decodeIfPresent(Int64.self, forKey: .totalCentimes) ?? 0
        nbEcheances = try c.decodeIfPresent(Int.self, forKey: .nbEcheances) ?? 0
        echeances = try c.decodeIfPresent([EcheancePlan].self, forKey: .echeances) ?? []
    }
}

/// Logique d'écran pure (testée hors iOS). Le serveur reste la référence pour toute règle.
public enum Prelevements {
    public static let messageCoupure = "La connexion a échoué : la signature n'est peut-être pas enregistrée. Rouvrez l'écran pour vérifier avant de recommencer."

    public static func libelleStatut(_ s: String) -> String {
        switch s {
        case "en_attente_signature": return "À signer"
        case "en_attente_controle": return "Papier en cours de contrôle"
        case "actif": return "Actif"
        case "suspendu": return "Suspendu"
        case "revoke": return "Révoqué"
        case "caduc": return "Caduc"
        case "remplace": return "Remplacé"
        default: return "Inconnu"
        }
    }

    public static func libelleOrigine(_ o: String) -> String {
        switch o {
        case "electronique": return "signé en ligne"
        case "papier": return "mandat papier"
        default: return "mandat historique, preuve non conservée"
        }
    }

    /// Un mandat à signer (nouveau ou avenant) : la seule action possible sur mobile (la signature se fait par passkey).
    public static func asigner(_ m: Mandat) -> Bool { m.statut == "en_attente_signature" || m.avenantEnAttente }

    /// Mandats vivants : ni révoqués, ni caducs, ni remplacés.
    public static func vivants(_ l: [Mandat]) -> [Mandat] { l.filter { !["revoke", "caduc", "remplace"].contains($0.statut) } }

    /// Pastille : mandats qui attendent une signature.
    public static func aSigner(_ l: [Mandat]) -> Int { l.filter(asigner).count }

    /// `12 345,60 €` (espaces fines, comme le web et Android).
    public static func euros(_ centimes: Int64) -> String {
        let abs = centimes.magnitude
        var entier = String(abs / 100)
        var groupes: [String] = []
        while entier.count > 3 {
            groupes.insert(String(entier.suffix(3)), at: 0)
            entier = String(entier.dropLast(3))
        }
        groupes.insert(entier, at: 0)
        let cts = String(format: "%02d", Int(abs % 100))
        return (centimes < 0 ? "-" : "") + groupes.joined(separator: "\u{202F}") + "," + cts + "\u{00A0}€"
    }

    public static func libelleNature(_ n: String) -> String { n == "annuelle" ? "Annonce annuelle" : "Annonce spécifique" }

    /// Annonces encore utiles : non annulées.
    public static func actives(_ l: [Prenotification]) -> [Prenotification] { l.filter { $0.annuleeLe == nil && $0.statut != "annulee" } }

    public static func total(_ p: Prenotification) -> Int64 { p.echeances.reduce(0) { $0 + $1.montantCentimes } }

    /// Ligne lisible d'une échéance annoncée : « F-2027-014 — Scolarité : 400,00 € le 05/04/2027 ».
    public static func ligne(_ e: EcheanceAnnoncee) -> String {
        let p = e.datePrevue.split(separator: "-")
        let jour = p.count == 3 ? "\(p[2])/\(p[1])/\(p[0])" : e.datePrevue
        return "\(e.factureNumero) — \(e.libelle) : \(euros(e.montantCentimes)) le \(jour)"
    }

    public static func libelleIncident(_ n: String) -> String {
        switch n {
        case "reject": return "Prélèvement rejeté"
        case "return": return "Prélèvement retourné"
        case "refund": return "Prélèvement remboursé"
        case "reversal": return "Prélèvement annulé par l'établissement"
        case "revocation": return "Prélèvement retiré avant le règlement"
        default: return "Incident de prélèvement"
        }
    }

    public static func libelleSuite(_ s: String) -> String {
        switch s {
        case "representation": return "L'échéance sera annoncée de nouveau."
        case "paiement_manuel": return "À régler par un autre moyen ; les prochaines échéances ne sont plus prélevées."
        case "echeance_rouverte": return "L'échéance est de nouveau à régler."
        default: return ""
        }
    }

    /// Incidents qui demandent une action de la famille : à régler par un autre moyen.
    public static func aRegler(_ l: [IncidentPrelevement]) -> Int { l.filter { $0.suite == "paiement_manuel" || $0.suite == "echeance_rouverte" }.count }

    /// Ce que la famille lit d'un remboursement : sans le vocabulaire interne (validation, seconde validation).
    public static func libelleRemboursement(_ s: String) -> String {
        switch s {
        case "a_valider", "attente_seconde_validation": return "Demande reçue, en cours de validation"
        case "valide": return "Validé, en cours d'envoi"
        case "remis": return "Envoyé à la banque, en attente d'exécution"
        case "execute": return "Effectué"
        case "rejete": return "Refusé par la banque : le montant est de nouveau disponible"
        case "annule": return "Annulé"
        default: return ""
        }
    }

    /// Ce que la famille lit de l'état de son plan : sans le vocabulaire du recouvrement.
    public static func libellePlan(_ s: String) -> String {
        switch s {
        case "demande": return "Votre demande est en cours d'examen"
        case "propose": return "Un plan vous est proposé : lisez-le puis signez ou refusez sur le site web"
        case "actif", "revocation_proposee": return "Plan en cours : aucune relance pendant qu'il est respecté"
        case "termine": return "Plan soldé, merci"
        case "revoque": return "Plan terminé : contactez l'établissement"
        case "refuse": return "Plan refusé"
        default: return ""
        }
    }

    /// Plans à afficher : ceux qui comptent encore pour la famille (ni refusés ni soldés).
    public static func plansVisibles(_ l: [PlanFamille]) -> [PlanFamille] { l.filter { $0.statut != "refuse" && $0.statut != "termine" } }

    /// Somme restant à la famille sur ses crédits.
    public static func totalCredits(_ l: [CreditFamille]) -> Int64 { l.reduce(0) { $0 + $1.resteCentimes } }

    public static func intentionSigner(_ id: String, _ defiId: String) -> String { "mandat-signature:\(id):\(defiId)" }
}

public extension ApiClient {
    func mesMandats() async throws -> [Mandat] { try await get("/paiements/mandats") }

    func mesPrenotifications() async throws -> [Prenotification] { try await get("/paiements/prenotifications") }

    func mesIncidentsPrelevement() async throws -> [IncidentPrelevement] { try await get("/paiements/mes-incidents") }

    func mesCreditsFamille() async throws -> [CreditFamille] { try await get("/paiements/mes-credits") }

    func mesPlansPaiement() async throws -> [PlanFamille] { try await get("/paiements/mes-plans") }

    func defiMandat(_ id: String) async throws -> DefiMandat {
        try decoder(try await envoyer("POST", "/paiements/mandats/\(seg(id))/signature/demarrage", corps: Data("{}".utf8)), brut: true)
    }

    /// `cle` : même clé pour la même signature tant que l'issue est incertaine (voir `ClesIntention`).
    func signerMandat(_ id: String, defiId: String, credential: [String: Any], cle: String? = nil) async throws -> Mandat {
        let corps = try JSONSerialization.data(withJSONObject: ["defi_id": defiId, "credential": credential])
        return try decoder(try await envoyer("POST", "/paiements/mandats/\(seg(id))/signature", corps: corps, cle: cle))
    }
}
