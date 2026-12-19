import Foundation

// Mon BTS (socle 51, lot PBA3-b), lecture seule. Miroir de `PostbacBts.kt` : l'étudiant en BTS voit ses modes d'évaluation, les
// **dates** de CCF à venir (jamais une note avant le jury, S-5106), ses bénéfices d'épreuve, ses crédits décidés, ses attestations
// et ses stages. Les décisions, l'attestation, le contrôle des stages et la pondération restent sur le web (D-003). Le serveur répond
// 404 à qui n'est pas étudiant en BTS. Décodé avec `.convertFromSnakeCase`.

public struct ModeBts: Decodable, Equatable, Sendable {
    public let epreuveCode: String
    /// `ccf` ou `ponctuel` (autres valeurs affichées telles quelles).
    public let mode: String
    public let motif: String?
    public init(epreuveCode: String, mode: String, motif: String? = nil) {
        self.epreuveCode = epreuveCode; self.mode = mode; self.motif = motif
    }
}

public struct CcfBts: Decodable, Equatable, Sendable {
    public let epreuveCode: String
    public let libelle: String
    public let prevueLe: String
    public init(epreuveCode: String, libelle: String, prevueLe: String) {
        self.epreuveCode = epreuveCode; self.libelle = libelle; self.prevueLe = prevueLe
    }
}

public struct CreditBts: Decodable, Equatable, Sendable {
    public let code: String
    public let uniteCode: String
    public let libelle: String
    public let credits: Int
    public let facultative: Bool
    /// `nil` : aucune décision. `true` : acquis. `false` : retiré (avec motif).
    public let acquis: Bool?
    public let motif: String?
    /// Un bénéfice valide existe : le crédit est proposé, jamais appliqué seul.
    public let propose: Bool

    public init(code: String, uniteCode: String, libelle: String, credits: Int, facultative: Bool = false,
                acquis: Bool? = nil, motif: String? = nil, propose: Bool = false) {
        self.code = code; self.uniteCode = uniteCode; self.libelle = libelle; self.credits = credits
        self.facultative = facultative; self.acquis = acquis; self.motif = motif; self.propose = propose
    }

    enum CodingKeys: String, CodingKey { case code, uniteCode, libelle, credits, facultative, acquis, motif, propose }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        code = try c.decode(String.self, forKey: .code)
        uniteCode = try c.decode(String.self, forKey: .uniteCode)
        libelle = try c.decode(String.self, forKey: .libelle)
        credits = try c.decode(Int.self, forKey: .credits)
        facultative = try c.decodeIfPresent(Bool.self, forKey: .facultative) ?? false
        acquis = try c.decodeIfPresent(Bool.self, forKey: .acquis)
        motif = try c.decodeIfPresent(String.self, forKey: .motif)
        propose = try c.decodeIfPresent(Bool.self, forKey: .propose) ?? false
    }
}

public struct CandidatureBts: Decodable, Equatable, Identifiable, Sendable {
    public let candidatId: String
    public let specialiteCode: String
    public let libelle: String
    public let session: Int
    public let voie: String
    public let forme: String
    public let modes: [ModeBts]
    public let ccfAVenir: [CcfBts]
    public let credits: [CreditBts]
    public let totalCredits: Int
    public var id: String { candidatId }

    public init(candidatId: String, specialiteCode: String, libelle: String, session: Int, voie: String, forme: String,
                modes: [ModeBts] = [], ccfAVenir: [CcfBts] = [], credits: [CreditBts] = [], totalCredits: Int = 0) {
        self.candidatId = candidatId; self.specialiteCode = specialiteCode; self.libelle = libelle; self.session = session
        self.voie = voie; self.forme = forme; self.modes = modes; self.ccfAVenir = ccfAVenir; self.credits = credits
        self.totalCredits = totalCredits
    }

    enum CodingKeys: String, CodingKey {
        case candidatId, specialiteCode, libelle, session, voie, forme, modes, ccfAVenir, credits, totalCredits
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        candidatId = try c.decode(String.self, forKey: .candidatId)
        specialiteCode = try c.decode(String.self, forKey: .specialiteCode)
        libelle = try c.decode(String.self, forKey: .libelle)
        session = try c.decode(Int.self, forKey: .session)
        voie = try c.decode(String.self, forKey: .voie)
        forme = try c.decode(String.self, forKey: .forme)
        modes = try c.decodeIfPresent([ModeBts].self, forKey: .modes) ?? []
        ccfAVenir = try c.decodeIfPresent([CcfBts].self, forKey: .ccfAVenir) ?? []
        credits = try c.decodeIfPresent([CreditBts].self, forKey: .credits) ?? []
        totalCredits = try c.decodeIfPresent(Int.self, forKey: .totalCredits) ?? 0
    }
}

public struct BeneficeBts: Decodable, Equatable, Sendable {
    public let epreuveCode: String
    public let valableJusquSession: Int
    public let renonce: Bool
    public init(epreuveCode: String, valableJusquSession: Int, renonce: Bool = false) {
        self.epreuveCode = epreuveCode; self.valableJusquSession = valableJusquSession; self.renonce = renonce
    }
}

public struct AttestationBts: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let totalCredits: Int
    public let conseilConsulteLe: String
    public let delivreeLe: String
    public let remplacee: Bool
    public init(id: String, totalCredits: Int, conseilConsulteLe: String, delivreeLe: String, remplacee: Bool = false) {
        self.id = id; self.totalCredits = totalCredits; self.conseilConsulteLe = conseilConsulteLe
        self.delivreeLe = delivreeLe; self.remplacee = remplacee
    }
}

public struct StageBts: Decodable, Equatable, Sendable {
    public let libelle: String
    public let du: String
    public let au: String
    public init(libelle: String, du: String, au: String) { self.libelle = libelle; self.du = du; self.au = au }
}

/// `GET /postbac/bts/moi`.
public struct MonBts: Decodable, Equatable, Sendable {
    public let eleveId: String
    public let candidatures: [CandidatureBts]
    public let benefices: [BeneficeBts]
    public let attestations: [AttestationBts]
    public let stages: [StageBts]

    public init(eleveId: String, candidatures: [CandidatureBts] = [], benefices: [BeneficeBts] = [],
                attestations: [AttestationBts] = [], stages: [StageBts] = []) {
        self.eleveId = eleveId; self.candidatures = candidatures; self.benefices = benefices
        self.attestations = attestations; self.stages = stages
    }

    enum CodingKeys: String, CodingKey { case eleveId, candidatures, benefices, attestations, stages }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        eleveId = try c.decode(String.self, forKey: .eleveId)
        candidatures = try c.decodeIfPresent([CandidatureBts].self, forKey: .candidatures) ?? []
        benefices = try c.decodeIfPresent([BeneficeBts].self, forKey: .benefices) ?? []
        attestations = try c.decodeIfPresent([AttestationBts].self, forKey: .attestations) ?? []
        stages = try c.decodeIfPresent([StageBts].self, forKey: .stages) ?? []
    }
}

public extension Module {
    static let postbacBts = Module(id: "postbac_bts", titre: "Mon BTS", ordre: 193, symbole: "list.bullet")
}

public extension ApiClient {
    func monBts() async throws -> MonBts { try await get(PostbacBts.chemin) }
}

public enum PostbacBts {
    public static let chemin = "/postbac/bts/moi"

    /// Visible de l'étudiant (profil élève) ; le serveur répond 404 à qui n'est pas en BTS et reste seul juge.
    public static let declaration = DeclarationModule(.postbacBts) { c in c.profil == .eleve }

    public static func libelleMode(_ mode: String) -> String {
        switch mode {
        case "ccf": return "Contrôle en cours de formation"
        case "ponctuel": return "Épreuve ponctuelle"
        default: return mode
        }
    }

    /// « Acquis », « Retiré », « Proposé, à confirmer par l'équipe » ou « Pas encore décidé ». Jamais appliqué seul.
    public static func etatCredit(_ c: CreditBts) -> String {
        if c.acquis == true { return "Acquis" }
        if c.acquis == false {
            if let m = c.motif, !m.trimmingCharacters(in: .whitespaces).isEmpty { return "Retiré : \(m)" }
            return "Retiré"
        }
        return c.propose ? "Proposé, à confirmer par l'équipe" : "Pas encore décidé"
    }

    public static func credits(_ n: Int) -> String { n > 1 ? "\(n) crédits" : "\(n) crédit" }

    public static func totalCredits(_ c: CandidatureBts) -> String {
        let possible = c.credits.filter { !$0.facultative }.reduce(0) { $0 + $1.credits }
        return "\(c.totalCredits) crédit(s) acquis sur \(possible)"
    }

    public static func libelleBenefice(_ b: BeneficeBts) -> String {
        b.renonce ? "Bénéfice de l'épreuve \(b.epreuveCode) : renoncé"
            : "Bénéfice de l'épreuve \(b.epreuveCode) valable jusqu'à la session \(b.valableJusquSession)"
    }

    /// `dateFr` : le conseil consulté, déjà au format d'affichage (le cœur ne connaît pas l'écran).
    public static func libelleAttestation(_ a: AttestationBts, dateFr: String) -> String {
        a.remplacee ? "Remplacée par une attestation plus récente" : "\(credits(a.totalCredits)), conseil consulté le \(dateFr)"
    }
}
