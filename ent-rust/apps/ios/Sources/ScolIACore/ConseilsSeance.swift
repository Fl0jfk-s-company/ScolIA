import Foundation

// Conseil de classe (socle 23), routes `/conseils/*` : préparer (avis), puis tenir la séance (émargement, appréciation et
// mentions de chaque élève, clôture). Planification et procès-verbal : web. Le serveur reste seul juge.

public struct ConseilResume: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let classe: String
    public let periode: String
    public let debutLocal: String
    public let salle: String?
    public let president: String
    public let etat: String
}

public struct AccueilConseils: Decodable, Sendable { public let conseils: [ConseilResume] }

public struct MentionConseil: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let libelle: String
    public let archivee: Bool
}

public struct ParticipantConseil: Decodable, Equatable, Sendable {
    public let userId: String
    public let nom: String
    public let role: String
    public let presence: String
    public let confidentialiteAcceptee: Bool?
}

public struct EleveSeanceConseil: Decodable, Equatable, Identifiable, Sendable {
    public let eleveId: String
    public let nom: String
    public let moyenneGenerale: Double?
    public let absences: Int
    public let absencesNonJustifiees: Int
    public let retards: Int
    public var id: String { eleveId }
}

public struct FicheConseil: Decodable, Equatable, Sendable {
    public let conseil: ConseilResume
    public let participants: [ParticipantConseil]
    public let eleves: [EleveSeanceConseil]
    public let mentions: [MentionConseil]
    public let peutPreparer: Bool
    public let preside: Bool
    public let secretaireDeSeance: Bool
}

public struct AvisConseil: Decodable, Equatable, Sendable {
    public let eleveId: String
    public let nature: String
    public let texte: String
}

public struct ExamenConseil: Decodable, Equatable, Sendable {
    public let eleveId: String
    public let etat: String
    public let appreciationConseil: String?
    public let avisExamen: String?
    public let propositionNature: String?
    public let propositionMotif: String?
    public let mentionTypeIds: [String]
}

public struct AvisConseilBody: Encodable, Equatable, Sendable {
    public let eleveId: String
    public let nature: String
    public let texte: String
    public init(eleveId: String, nature: String, texte: String) {
        self.eleveId = eleveId; self.nature = nature; self.texte = texte
    }
}

public struct EmargementConseilBody: Encodable, Equatable, Sendable {
    public let userId: String
    public let presence: String
    public let confidentialite: Bool
    public init(userId: String, presence: String, confidentialite: Bool = false) {
        self.userId = userId
        self.presence = presence
        self.confidentialite = confidentialite
    }
}

/// Arrêt de l'examen d'un élève. L'avis d'examen et la proposition saisis sur le web sont renvoyés tels quels.
public struct ArretExamenBody: Encodable, Equatable, Sendable {
    public let eleveId: String
    public let appreciationConseil: String?
    public let avisExamen: String?
    public let propositionNature: String?
    public let propositionMotif: String?
    public let mentionTypeIds: [String]
    public let motifModification: String?
}

public struct ArretEnLotBody: Encodable, Equatable, Sendable { public let eleveIds: [String] }

public extension Module {
    static let conseilsSeance = Module(id: "conseilsSeance", titre: "Conseil de classe", ordre: 236, symbole: "person.3")
}

public enum ConseilsSeance {
    /// Personnel qui prépare un conseil ; chaque appel est rejugé par le serveur (acteur de CE conseil).
    public static let declaration = DeclarationModule(.conseilsSeance) { c in
        c.profil == .personnel && c.a("conseils.preparer")
    }

    public static let presences: [(code: String, libelle: String)] = [
        ("present", "Présent"), ("distance", "À distance"), ("excuse", "Excusé"), ("absent", "Absent"),
    ]

    public static func libelleEtat(_ etat: String) -> String {
        switch etat {
        case "planifie": return "Planifié"
        case "prepare": return "En préparation"
        case "en_seance": return "En séance"
        case "tenu": return "Tenu"
        case "clos": return "Clos"
        case "annule": return "Annulé"
        default: return etat
        }
    }

    /// « Moyenne 12,46 · 2 demi-journée(s) d'absence · 1 retard(s) »
    public static func resumeEleve(_ e: EleveSeanceConseil) -> String {
        let moyenne = e.moyenneGenerale.map { "Moyenne " + String(format: "%.2f", $0).replacingOccurrences(of: ".", with: ",") }
            ?? "Pas de moyenne"
        return "\(moyenne) · \(e.absences) demi-journée(s) d'absence · \(e.retards) retard(s)"
    }

    public static func avisValide(_ texte: String) -> Bool {
        let t = texte.trimmingCharacters(in: .whitespacesAndNewlines)
        return !t.isEmpty && t.count <= 600
    }

    /// La séance s'ouvre depuis la préparation, par le président ou le secrétaire.
    public static func peutOuvrirSeance(_ f: FicheConseil) -> Bool {
        f.conseil.etat == "prepare" && (f.preside || f.secretaireDeSeance)
    }

    /// Les avis se ferment à l'ouverture de la séance.
    public static func peutDeposerAvis(_ f: FicheConseil) -> Bool { f.peutPreparer && f.conseil.etat == "prepare" }

    /// Émarger : président ou secrétaire.
    public static func peutEmarger(_ f: FicheConseil) -> Bool {
        f.conseil.etat == "en_seance" && (f.preside || f.secretaireDeSeance)
    }

    /// Arrêter un examen et clore : le président seul.
    public static func peutArreter(_ f: FicheConseil) -> Bool { f.conseil.etat == "en_seance" && f.preside }

    /// Élèves sans examen arrêté : ceux que « arrêter les autres sans remarque » concerne.
    public static func restants(_ f: FicheConseil, _ examens: [ExamenConseil]) -> [String] {
        let faits = Set(examens.filter { $0.etat == "arrete" }.map(\.eleveId))
        return f.eleves.map(\.eleveId).filter { !faits.contains($0) }
    }

    /// Corps d'arrêt : garde ce qui n'est pas saisi sur le téléphone. Un examen déjà arrêté exige un motif de modification.
    public static func corpsArret(_ eleve: String, appreciation: String, mentions: Set<String>, ancien: ExamenConseil?, motif: String) -> ArretExamenBody {
        let a = appreciation.trimmingCharacters(in: .whitespacesAndNewlines)
        let m = motif.trimmingCharacters(in: .whitespacesAndNewlines)
        return ArretExamenBody(
            eleveId: eleve,
            appreciationConseil: a.isEmpty ? nil : a,
            avisExamen: ancien?.avisExamen,
            propositionNature: ancien?.propositionNature,
            propositionMotif: ancien?.propositionMotif,
            mentionTypeIds: mentions.sorted(),
            motifModification: (ancien?.etat == "arrete" && !m.isEmpty) ? m : nil
        )
    }
}

public extension ApiClient {
    func conseilsDeClasse() async throws -> [ConseilResume] {
        let a: AccueilConseils = try await get("/conseils")
        return a.conseils
    }

    func ficheConseil(_ id: String) async throws -> FicheConseil { try await get("/conseils/\(seg(id))") }
    func avisDuConseil(_ id: String) async throws -> [AvisConseil] { try await get("/conseils/\(seg(id))/avis") }
    func examensConseil(_ id: String) async throws -> [ExamenConseil] { try await get("/conseils/\(seg(id))/examens") }

    func deposerAvisConseil(_ id: String, _ corps: AvisConseilBody, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/conseils/\(seg(id))/avis", corps: try Self.encodeur.encode(corps), cle: cle)
    }

    func ouvrirSeanceConseil(_ id: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/conseils/\(seg(id))/seance/ouvrir", corps: nil, cle: cle)
    }

    func emargerConseil(_ id: String, _ corps: EmargementConseilBody, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/conseils/\(seg(id))/seance/emargement", corps: try Self.encodeur.encode(corps), cle: cle)
    }

    func arreterExamenConseil(_ id: String, _ corps: ArretExamenBody, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/conseils/\(seg(id))/examens", corps: try Self.encodeur.encode(corps), cle: cle)
    }

    func arreterEnLotConseil(_ id: String, _ eleves: [String], cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/conseils/\(seg(id))/examens/en-lot", corps: try Self.encodeur.encode(ArretEnLotBody(eleveIds: eleves)), cle: cle)
    }

    func cloturerSeanceConseil(_ id: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/conseils/\(seg(id))/seance/cloturer", corps: nil, cle: cle)
    }
}
