import Foundation

// Portes ouvertes et rendez-vous d'inscription (équipe), miroir de `AccueilVisites.kt`. Source :
// `ent-api/src/accueil_public.rs`. Le mobile porte le jour J : planning, pointage, visiteur sans rendez-vous, rendez-vous
// venus ou non. Le serveur juge les droits.

public struct EditionPo: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let statut: String
    public let titre: String
    public let jour: String
    public let inscrits: Int
    public let venus: Int
    public init(id: String, statut: String, titre: String, jour: String, inscrits: Int = 0, venus: Int = 0) {
        self.id = id; self.statut = statut; self.titre = titre; self.jour = jour; self.inscrits = inscrits; self.venus = venus
    }
}

public struct VisiteurPo: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let nom: String
    public let prenom: String
    public let telephone: String
    public let nbPersonnes: Int
    public let statut: String
    public init(id: String, nom: String, prenom: String = "", telephone: String = "", nbPersonnes: Int = 1, statut: String) {
        self.id = id; self.nom = nom; self.prenom = prenom; self.telephone = telephone
        self.nbPersonnes = nbPersonnes; self.statut = statut
    }
}

public struct CreneauPo: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let cycle: String
    public let heure: String
    public let places: Int
    public let restantes: Int
    public let visiteurs: [VisiteurPo]
}

public struct PlanningPo: Decodable, Equatable, Sendable {
    public let edition: EditionPo
    public let creneaux: [CreneauPo]
}

public struct RdvInscription: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let direction: String
    public let debut: String
    public let statut: String
    public let elevePrenom: String
    public let eleveNom: String
    public let niveau: String
    public let responsableNom: String
    public let telephone: String
    public let fratrie: [String]
}

/// Logique d'écran pure (testée sans appareil).
public enum AccueilVisites {
    /// L'édition du jour ou la prochaine ; à défaut la dernière passée. Les archives et brouillons sont écartés.
    public static func editionCourante(_ l: [EditionPo], aujourdhui: String) -> EditionPo? {
        let vivantes = l.filter { $0.statut == "ouverte" || $0.statut == "close" }
        return vivantes.filter { $0.jour >= aujourdhui }.min { $0.jour < $1.jour }
            ?? vivantes.max { $0.jour < $1.jour }
    }

    public static func titreCreneau(_ c: CreneauPo) -> String { "\(c.heure) · \(c.cycle) · \(c.restantes) place(s) libre(s)" }

    /// Pointer, ou retirer le pointage ; rien si l'inscription est annulée.
    public static func gestePointage(_ v: VisiteurPo) -> String? {
        switch v.statut {
        case "inscrit": return "venu"
        case "venu": return "inscrit"
        default: return nil
        }
    }

    private static let paris = TimeZone(identifier: "Europe/Paris")!

    private static func format(_ modele: String) -> DateFormatter {
        let f = DateFormatter()
        f.locale = Locale(identifier: "fr_FR")
        f.timeZone = paris
        f.dateFormat = modele
        return f
    }

    public static func jour(_ date: Date) -> String { format("yyyy-MM-dd").string(from: date) }

    public static func moment(_ utc: String) -> String {
        let iso = ISO8601DateFormatter()
        var date = iso.date(from: utc)
        if date == nil {
            iso.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
            date = iso.date(from: utc)
        }
        guard let d = date else { return utc }
        return format("EEEE d MMMM 'à' HH'h'mm").string(from: d)
    }
}

public extension ApiClient {
    func editionsPortesOuvertes() async throws -> [EditionPo] { try await get("/portes-ouvertes/gestion/editions") }
    func planningPortesOuvertes(_ id: String) async throws -> PlanningPo {
        try await get("/portes-ouvertes/gestion/editions/\(seg(id))/planning")
    }
    func pointerVisiteur(_ id: String, action: String) async throws {
        _ = try await envoyer("POST", "/portes-ouvertes/gestion/visites/\(seg(id))/\(seg(action))", corps: nil)
    }
    func ajouterVisiteur(creneauId: String, nom: String) async throws {
        let corps = try JSONSerialization.data(withJSONObject: ["creneau_id": creneauId, "nom": nom, "nb_personnes": 1])
        _ = try await envoyer("POST", "/portes-ouvertes/gestion/visites", corps: corps)
    }
    func rendezVousInscription() async throws -> [RdvInscription] { try await get("/rdv-inscription/gestion/rendez-vous") }
    func marquerRendezVous(_ id: String, action: String) async throws {
        let corps = try JSONSerialization.data(withJSONObject: ["action": action])
        _ = try await envoyer("POST", "/rdv-inscription/gestion/rendez-vous/\(seg(id))", corps: corps)
    }
}

// MARK: - Module (registre)

public extension Module {
    static let accueilVisites = Module(id: "accueil_visites", titre: "Visites et rendez-vous", ordre: 144, symbole: "person.2")
}

public extension AccueilVisites {
    static let declaration = DeclarationModule(.accueilVisites) { c in
        c.profil == .personnel && (c.a("accueil.visiteurs") || c.a("inscriptions.gerer"))
    }
}
