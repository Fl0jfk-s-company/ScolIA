import Foundation

// Conventions de stage (socle 39, lot ST1 c), élève et responsables, miroir de `ConventionsStage.kt`. La signature se fait
// par le lien personnel reçu par courriel (page web) ; la validation et le suivi restent sur le web (D-003).

public struct MaConvention: Decodable, Equatable, Identifiable, Sendable {
    public let stageId: String
    public let eleve: String
    public let organisme: String
    public let du: String
    public let au: String
    /// `a_signer`, `signee`.
    public let etat: String
    /// Vrai si la signature de ce compte est encore attendue.
    public let aSigner: Bool

    public var id: String { stageId }

    public init(stageId: String, eleve: String, organisme: String, du: String, au: String, etat: String, aSigner: Bool = false) {
        self.stageId = stageId
        self.eleve = eleve
        self.organisme = organisme
        self.du = du
        self.au = au
        self.etat = etat
        self.aSigner = aSigner
    }
}

public struct EnvoisConvention: Decodable, Equatable, Sendable {
    public let envoyes: Int
    public let sansAdresse: [String]

    public init(envoyes: Int = 0, sansAdresse: [String] = []) {
        self.envoyes = envoyes
        self.sansAdresse = sansAdresse
    }
}

/// Un stage de l'élève (`MonAttestationDto`) : seul ce qui sert à l'évaluation de l'accueil.
public struct StageAEvaluer: Decodable, Equatable, Identifiable, Sendable {
    public let stageId: String
    public let organisme: String
    public let peutEvaluerAccueil: Bool

    public var id: String { stageId }
}

/// L'avis de l'élève (L124-4) : notes de 1 à 4.
public struct AvisAccueil: Encodable, Equatable, Sendable {
    public var accueil = 0
    public var encadrement = 0
    public var activites = 0
    public var securite = 0
    public var recommande = false
    public var commentaire = ""

    public init() {}

    public var complet: Bool { [accueil, encadrement, activites, securite].allSatisfy { (1...4).contains($0) } }
}

public extension Module {
    static let conventionsStage = Module(id: "conventionsStage", titre: "Conventions de stage", ordre: 176, symbole: "signature")
}

public extension DeclarationModule {
    static let conventionsStage = DeclarationModule(.conventionsStage) { $0.profil == .famille || $0.profil == .eleve }
}

public extension ApiClient {
    func mesConventionsStage() async throws -> [MaConvention] { try await get("/stages/mes-conventions") }

    func monLienConvention(_ stageId: String) async throws -> EnvoisConvention {
        try await post(ConventionsStage.chemin(stageId, "lien"), [:])
    }

    func alerterStage(_ stageId: String, type: String, motif: String) async throws {
        let corps = try JSONEncoder().encode(["type_signalement": type, "motif": motif])
        _ = try await envoyer("POST", ConventionsStage.chemin(stageId, "alerte"), corps: corps)
    }

    func stagesAEvaluer() async throws -> [StageAEvaluer] {
        let l: [StageAEvaluer] = try await get("/stages/mes-attestations")
        return l.filter(\.peutEvaluerAccueil)
    }

    func evaluerAccueilStage(_ stageId: String, _ avis: AvisAccueil) async throws {
        let corps = try JSONEncoder().encode(avis)
        _ = try await envoyer("POST", "/stages/mes-attestations/\(seg(stageId))/accueil", corps: corps)
    }

    func conventionStagePdf(_ stageId: String) async throws -> Data {
        try await envoyer("GET", ConventionsStage.chemin(stageId, "pdf"), corps: nil)
    }
}

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur décide.
public enum ConventionsStage {
    public static func chemin(_ stageId: String, _ fin: String) -> String { "/stages/mes-conventions/\(seg(stageId))/\(fin)" }

    public static func etat(_ c: MaConvention) -> String {
        if c.aSigner { return "À signer" }
        return c.etat == "signee" ? "Signée" : "Signatures en cours"
    }

    public static func detail(_ c: MaConvention) -> String {
        "\(c.organisme) · du \(MesMissions.jour(c.du)) au \(MesMissions.jour(c.au)) · \(etat(c))"
    }

    /// `aide` pour tous, `protege` pour l'élève seul : le serveur le refuse à un responsable.
    public static func motifsAlerte(estEleve: Bool) -> [(String, String)] {
        var l = [("aide", "J'ai besoin d'aide sur mon stage")]
        if estEleve { l.append(("protege", "Discrimination ou violence sexiste ou sexuelle")) }
        return l
    }

    public static let reponsesAccueil = ["Pas du tout", "Plutôt non", "Plutôt oui", "Tout à fait"]
    public static let avisAccueil = "Sans effet sur votre évaluation. L'organisme ne voit pas vos réponses."

    public static let urgence = "En cas de danger immédiat, appelez le 17 ou le 112."

    public static func compteRendu(_ e: EnvoisConvention) -> String {
        e.envoyes > 0
            ? "Votre lien de signature est parti par courriel."
            : "Aucun courriel n'est connu pour vous : signez sur papier auprès de l'établissement."
    }
}
