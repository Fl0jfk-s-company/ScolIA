import Foundation

// Santé : « famille et remise » d'un élève présent à l'infirmerie (socle 34, lot S2b), miroir de `SanteFamille.kt`.
// Sources : `ent-db/src/sante_s2b.rs` et `ent-api/src/sante_s2b.rs`. Le serveur décide de tout (personnes interdites jamais
// proposées, majeur, confidentiel). Données de santé : jamais en cache hors ligne, lues à chaque ouverture (tracées).
// Le décodeur convertit `snake_case` (`telephone_2` devient `telephone2`).

public struct JoignableSante: Decodable, Equatable, Identifiable, Sendable {
    public let personneId: String
    public let nom: String
    public let relation: String
    public let titulaire: Bool
    public let telephone: String?
    public let telephone2: String?
    public let peutRecuperer: Bool
    public var id: String { personneId }

    public init(personneId: String, nom: String, relation: String = "", titulaire: Bool = false, telephone: String? = nil,
                telephone2: String? = nil, peutRecuperer: Bool = false) {
        self.personneId = personneId; self.nom = nom; self.relation = relation; self.titulaire = titulaire
        self.telephone = telephone; self.telephone2 = telephone2; self.peutRecuperer = peutRecuperer
    }
}

/// Consigne rouge : nom seulement, aucun motif.
public struct InterditeSante: Decodable, Equatable, Identifiable, Sendable {
    public let personneId: String
    public let nom: String
    public var id: String { personneId }
}

public struct AppelSante: Decodable, Equatable, Sendable {
    public let personneId: String?
    public let resultat: String
    public let appeleLe: String
}

public struct RemiseSante: Decodable, Equatable, Sendable {
    public let mode: String
    public let personneId: String?
    public let remisLe: String
}

/// `GET /sante/mouvements/{id}/famille`.
public struct FamilleSante: Decodable, Equatable, Sendable {
    public let mouvementId: String
    public let eleveId: String
    public let majeur: Bool
    public let interneCeSoir: Bool
    public let confidentiel: Bool
    public let joignables: [JoignableSante]
    public let interdites: [InterditeSante]
    public let interdictionNonNominative: Bool
    public let appels: [AppelSante]
    public let rappelDemande: Bool
    public let presentationsRefusees: Int64
    public let remise: RemiseSante?
    public let consigne: String?

    public init(mouvementId: String, eleveId: String, majeur: Bool = false, interneCeSoir: Bool = false, confidentiel: Bool = false,
                joignables: [JoignableSante] = [], interdites: [InterditeSante] = [], interdictionNonNominative: Bool = false,
                appels: [AppelSante] = [], rappelDemande: Bool = false, presentationsRefusees: Int64 = 0,
                remise: RemiseSante? = nil, consigne: String? = nil) {
        self.mouvementId = mouvementId; self.eleveId = eleveId; self.majeur = majeur; self.interneCeSoir = interneCeSoir
        self.confidentiel = confidentiel; self.joignables = joignables; self.interdites = interdites
        self.interdictionNonNominative = interdictionNonNominative; self.appels = appels; self.rappelDemande = rappelDemande
        self.presentationsRefusees = presentationsRefusees; self.remise = remise; self.consigne = consigne
    }
}

public struct AppelFamilleBody: Encodable, Equatable, Sendable {
    public let personneId: String
    public let resultat: String
    public let accordMajeur: Bool
    public init(personneId: String, resultat: String, accordMajeur: Bool = false) {
        self.personneId = personneId; self.resultat = resultat; self.accordMajeur = accordMajeur
    }
}

public struct AccordMajeurBody: Encodable, Equatable, Sendable {
    public let accordMajeur: Bool
    public init(accordMajeur: Bool = false) { self.accordMajeur = accordMajeur }
}

public struct RemiseSanteBody: Encodable, Equatable, Sendable {
    public let mode: String
    public let personneId: String?
    public let pieceControlee: Bool
    public let preuve: String?
    public let accordMajeur: Bool
    public init(mode: String, personneId: String? = nil, pieceControlee: Bool = false, preuve: String? = nil, accordMajeur: Bool = false) {
        self.mode = mode; self.personneId = personneId; self.pieceControlee = pieceControlee; self.preuve = preuve
        self.accordMajeur = accordMajeur
    }
}

public struct PresentationBody: Encodable, Equatable, Sendable {
    public let personneId: String?
    public let cause: String
    public init(personneId: String? = nil, cause: String) { self.personneId = personneId; self.cause = cause }
}

public struct PresentationRefuseeSante: Decodable, Equatable, Sendable {
    public let id: String
    public let consigne: String
}

public struct InformationSante: Decodable, Equatable, Sendable {
    public let nouvelle: Bool
}

/// Logique d'écran pure (testée hors iOS).
public enum FamilleRemise {
    public static let resultats = ["joint", "messagerie", "sans_reponse", "numero_errone"]

    public static func libelleResultat(_ r: String) -> String {
        switch r {
        case "joint": return "Joint"
        case "messagerie": return "Messagerie"
        case "sans_reponse": return "Sans réponse"
        case "numero_errone": return "Numéro erroné"
        case "rappel_demande": return "Rappel demandé"
        default: return r
        }
    }

    public static func libelleMode(_ m: String) -> String {
        switch m {
        case "famille": return "Remis à la famille"
        case "transport_famille": return "Transport organisé par la famille"
        case "majeur_seul": return "Élève majeur : part seul"
        case "internat": return "Remis à l'internat"
        default: return m
        }
    }

    public static func accompagne(_ mode: String) -> Bool { mode == "famille" || mode == "transport_famille" }

    /// Appeler la famille : jamais pour un passage confidentiel ; pour un majeur, avec son accord.
    public static func contactPermis(_ f: FamilleSante, _ accordMajeur: Bool) -> Bool { !f.confidentiel && (!f.majeur || accordMajeur) }

    /// Avis automatiques (rappel, information) : jamais pour un majeur ni un passage confidentiel.
    public static func avisPermis(_ f: FamilleSante) -> Bool { !f.confidentiel && !f.majeur }

    public static func remisables(_ f: FamilleSante) -> [JoignableSante] { f.joignables.filter(\.peutRecuperer) }

    public static func modes(_ f: FamilleSante) -> [String] {
        var l: [String] = []
        if !remisables(f).isEmpty { l += ["famille", "transport_famille"] }
        if f.majeur { l.append("majeur_seul") }
        if f.interneCeSoir { l.append("internat") }
        return l
    }

    public static func numeros(_ j: JoignableSante) -> [String] {
        [j.telephone, j.telephone2].compactMap { $0 }.filter { !$0.trimmingCharacters(in: .whitespaces).isEmpty }
    }

    /// `nil` : recevable.
    public static func erreurRemise(_ f: FamilleSante, _ mode: String, _ personneId: String?, _ piece: Bool, _ accordMajeur: Bool) -> String? {
        if !modes(f).contains(mode) { return "Mode de remise indisponible." }
        if !accompagne(mode) { return nil }
        if !remisables(f).contains(where: { $0.personneId == personneId }) { return "Choisissez la personne qui prend l'élève." }
        if !piece { return "Contrôlez la pièce d'identité avant la remise." }
        if f.majeur && !accordMajeur { return "Élève majeur : son accord est nécessaire." }
        return nil
    }

    /// Sur mobile, la preuve est « remis à » (pas de signature sur tablette).
    public static func corpsRemise(_ mode: String, _ personneId: String?, _ piece: Bool, _ accordMajeur: Bool) -> RemiseSanteBody {
        accompagne(mode)
            ? RemiseSanteBody(mode: mode, personneId: personneId, pieceControlee: piece, preuve: "remis_a", accordMajeur: accordMajeur)
            : RemiseSanteBody(mode: mode)
    }

    /// Une personne autorisée qui se présente sans pièce ; sinon le serveur calcule la cause.
    public static func presentation(_ j: JoignableSante) -> PresentationBody {
        PresentationBody(personneId: j.personneId, cause: j.peutRecuperer ? "piece_absente" : "non_autorisee")
    }

    public static func intentionAppel(_ mouvementId: String, _ c: AppelFamilleBody) -> String {
        "sante-appel-famille:\(mouvementId)\u{1F}\(c.personneId)\u{1F}\(c.resultat)"
    }

    public static func intentionRappel(_ mouvementId: String) -> String { "sante-rappel:\(mouvementId)" }
    public static func intentionInformation(_ mouvementId: String) -> String { "sante-information:\(mouvementId)" }

    public static func intentionRemise(_ mouvementId: String, _ c: RemiseSanteBody) -> String {
        "sante-remise:\(mouvementId)\u{1F}\(c.mode)\u{1F}\(c.personneId ?? "")"
    }

    public static func intentionRefus(_ mouvementId: String, _ c: PresentationBody) -> String {
        "sante-refus:\(mouvementId)\u{1F}\(c.personneId ?? "")\u{1F}\(c.cause)"
    }
}

public extension ApiClient {
    private func cheminFamille(_ mouvementId: String, _ suite: String) -> String { "/sante/mouvements/\(seg(mouvementId))/\(suite)" }

    func familleSante(_ mouvementId: String) async throws -> FamilleSante { try await get(cheminFamille(mouvementId, "famille")) }

    func noterAppelFamille(_ mouvementId: String, _ corps: AppelFamilleBody, cle: String? = nil) async throws -> FamilleSante {
        try decoder(try await envoyer("POST", cheminFamille(mouvementId, "famille/appels"), corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func demanderRappelFamille(_ mouvementId: String, _ corps: AccordMajeurBody, cle: String? = nil) async throws -> FamilleSante {
        try decoder(try await envoyer("POST", cheminFamille(mouvementId, "famille/rappel"), corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func informerFamille(_ mouvementId: String, _ corps: AccordMajeurBody, cle: String? = nil) async throws -> InformationSante {
        try decoder(try await envoyer("POST", cheminFamille(mouvementId, "famille/information"), corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func remettreEleveSante(_ mouvementId: String, _ corps: RemiseSanteBody, cle: String? = nil) async throws -> MouvementRendu {
        try decoder(try await envoyer("POST", cheminFamille(mouvementId, "remise"), corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func refuserPresentation(_ mouvementId: String, _ corps: PresentationBody, cle: String? = nil) async throws -> PresentationRefuseeSante {
        try decoder(try await envoyer("POST", cheminFamille(mouvementId, "remise/refus"), corps: try Self.encodeur.encode(corps), cle: cle))
    }
}
