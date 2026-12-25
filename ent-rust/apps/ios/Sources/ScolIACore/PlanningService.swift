import Foundation

// Planning de service des personnels, miroir de `PlanningService.kt` : ses propres services et la réponse aux échanges.
// La tenue du planning reste sur le web (D-003).

public struct ServiceJour: Decodable, Equatable, Sendable {
    public let posteId: String
    public let posteLibelle: String
    public let jour: String
    public let heureDebut: String
    public let heureFin: String
    public let absent: Bool
}

public struct EchangeService: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let etat: String
    public let jourCede: String
    public let jourRendu: String?
    public let demandeurNom: String
    public let receveurNom: String
    public let posteCede: String
    public let posteRendu: String?
    /// `demandeur`, `receveur`, ou absent (vu en gestion, traité sur le web).
    public let maPlace: String?

    public init(id: String, etat: String, jourCede: String, jourRendu: String? = nil, demandeurNom: String = "",
                receveurNom: String = "", posteCede: String = "", posteRendu: String? = nil, maPlace: String? = nil) {
        self.id = id
        self.etat = etat
        self.jourCede = jourCede
        self.jourRendu = jourRendu
        self.demandeurNom = demandeurNom
        self.receveurNom = receveurNom
        self.posteCede = posteCede
        self.posteRendu = posteRendu
        self.maPlace = maPlace
    }
}

public enum PlanningService {
    public static func titre(_ s: ServiceJour) -> String { "\(MesMissions.jour(s.jour)) : \(s.posteLibelle)" }

    public static func horaire(_ s: ServiceJour) -> String { "\(s.heureDebut.prefix(5)) - \(s.heureFin.prefix(5))" }

    public static func aRepondre(_ e: EchangeService) -> Bool { e.etat == "demande" && e.maPlace == "receveur" }

    /// Mes échanges, ceux qui attendent ma réponse d'abord.
    public static func miens(_ l: [EchangeService]) -> [EchangeService] {
        let miens = l.filter { $0.maPlace != nil }
        return miens.filter { aRepondre($0) } + miens.filter { !aRepondre($0) }
    }

    public static func texte(_ e: EchangeService) -> String {
        let base = "\(e.demandeurNom) cède à \(e.receveurNom) : \(e.posteCede) du \(MesMissions.jour(e.jourCede))"
        guard let rendu = e.jourRendu else { return base }
        return "\(base), contre \(e.posteRendu ?? "") du \(MesMissions.jour(rendu))"
    }

    public static func etat(_ e: EchangeService) -> String {
        switch e.etat {
        case "demande": return "Attend la réponse"
        case "accepte": return "Accepté, à valider"
        case "valide": return "Validé"
        case "refuse": return "Refusé"
        default: return "Annulé"
        }
    }

    /// Du lundi de la semaine en cours au dimanche de la suivante, en `AAAA-MM-JJ`.
    public static func periode(_ maintenant: Date = Date(), fuseau: TimeZone = .current) -> (du: String, au: String) {
        var cal = Calendar(identifier: .iso8601)
        cal.timeZone = fuseau
        let lundi = cal.dateInterval(of: .weekOfYear, for: maintenant)?.start ?? maintenant
        let fin = cal.date(byAdding: .day, value: 13, to: lundi) ?? maintenant
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.calendar = cal
        f.timeZone = fuseau
        f.dateFormat = "yyyy-MM-dd"
        return (f.string(from: lundi), f.string(from: fin))
    }
}

public extension Module {
    static let planningService = Module(id: "planningService", titre: "Mon planning de service", ordre: 138, symbole: "calendar")
}

public extension PlanningService {
    /// Tout membre du personnel ; le serveur ne rend que ses propres services.
    static let declaration = DeclarationModule(.planningService) { c in c.profil == .personnel }
}

public extension ApiClient {
    func monPlanningService(du: String, au: String) async throws -> [ServiceJour] {
        try await get("/planning/moi?du=\(du)&au=\(au)")
    }

    func echangesService() async throws -> [EchangeService] {
        try await get("/planning/echanges")
    }

    func repondreEchangeService(id: String, accepter: Bool) async throws {
        _ = try await envoyer("POST", "/planning/echanges/\(id)/\(accepter ? "acceptation" : "refus")", corps: Data("{}".utf8))
    }
}
