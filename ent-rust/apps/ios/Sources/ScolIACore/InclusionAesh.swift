import Foundation

// Inclusion (socle 35, lot IN4), miroir mobile des routes de `inclusion_in4a.rs` : accompagnement humain (AESH) — affectation, plages,
// fin, synthèse pour la direction et le référent ; « mes accompagnés » et les notes de l'AESH sont dans `Inclusion.swift` (IN10a).
// Santé indirecte : jamais de cache hors ligne (préfixe `/inclusion/`), jamais dans les journaux.

public extension Module {
    static let inclusionAesh = Module(id: "inclusionAesh", titre: "Accompagnements AESH", ordre: 116, symbole: "person.2.badge.gearshape")
}

/// `GET /inclusion/accompagnements` : un accompagnement ; `au` vide tant qu'il est en cours ; `du` et `au` au format `AAAA-MM-JJ`.
public struct AccompagnementVue: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let eleveId: String
    public let nom: String
    public let prenom: String
    public let agentId: String
    public let agentNom: String
    public let typeAccompagnement: String
    public let minutesNotifiees: Int
    public let du: String
    public let au: String?
    public let motifFin: String?
    public let temporaire: Bool
    public let plages: [PlageAccompagnement]
    public let minutesPlanifiees: Int

    public var enCours: Bool { au == nil }
}

/// Une plage qui recoupe celle d'un autre accompagnement de l'AESH : avertissement, l'enregistrement a eu lieu.
public struct ConflitPlage: Decodable, Equatable, Sendable {
    public let jourSemaine: Int
    public let debut: String
    public let fin: String
    public let autreAccompagnementId: String
    public let autreEleveNom: String
    public let autreElevePrenom: String
}

public struct PlagesDefinies: Decodable, Equatable, Sendable {
    public let accompagnement: AccompagnementVue
    public let conflits: [ConflitPlage]
}

/// `GET /inclusion/accompagnement-synthese` : minutes notifiées par la MDPH et minutes réellement planifiées, par élève.
public struct SyntheseAccompagnement: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { eleveId }
    public let eleveId: String
    public let nom: String
    public let prenom: String
    public let minutesNotifiees: Int
    public let minutesPlanifiees: Int
}

/// `POST /inclusion/accompagnements` : `du` facultatif (`AAAA-MM-JJ`, jour de l'établissement par défaut).
public struct AffecterBody: Encodable, Equatable, Sendable {
    public let eleveId: String
    public let agentId: String
    public let typeAccompagnement: String
    public let minutesNotifiees: Int
    public let du: String?
    public let temporaire: Bool
    public init(eleveId: String, agentId: String, typeAccompagnement: String, minutesNotifiees: Int, du: String? = nil, temporaire: Bool = false) {
        self.eleveId = eleveId; self.agentId = agentId; self.typeAccompagnement = typeAccompagnement
        self.minutesNotifiees = minutesNotifiees; self.du = du; self.temporaire = temporaire
    }
}

/// `POST /inclusion/accompagnements/{id}/plages` : remplace toutes les plages de l'accompagnement.
public struct DefinirPlagesBody: Encodable, Equatable, Sendable {
    public let plages: [PlageAccompagnement]
    public init(plages: [PlageAccompagnement]) { self.plages = plages }
}

/// `POST /inclusion/accompagnements/{id}/fin`.
public struct FinAccompagnementBody: Encodable, Equatable, Sendable {
    public let motif: String
    public init(motif: String) { self.motif = motif }
}

public extension ApiClient {
    /// Direction et référent : les accompagnements, en cours par défaut ; `clos` ajoute les terminés, `eleve` filtre.
    func inclusionAccompagnements(eleve: String? = nil, clos: Bool = false) async throws -> [AccompagnementVue] {
        var params: [String] = []
        if let eleve { params.append("eleve=\(q(eleve))") }
        if clos { params.append("clos=true") }
        return try await get("/inclusion/accompagnements" + (params.isEmpty ? "" : "?" + params.joined(separator: "&")))
    }

    func inclusionAffecter(_ corps: AffecterBody, cle: String? = nil) async throws -> AccompagnementVue {
        try decoder(try await envoyer("POST", "/inclusion/accompagnements", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func inclusionDefinirPlages(_ id: String, _ corps: DefinirPlagesBody, cle: String? = nil) async throws -> PlagesDefinies {
        try decoder(try await envoyer("POST", "/inclusion/accompagnements/\(seg(id))/plages", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    /// Réponse sans corps (204).
    func inclusionTerminerAccompagnement(_ id: String, _ corps: FinAccompagnementBody, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/inclusion/accompagnements/\(seg(id))/fin", corps: try Self.encodeur.encode(corps), cle: cle)
    }

    func inclusionSyntheseAccompagnement() async throws -> [SyntheseAccompagnement] { try await get("/inclusion/accompagnement-synthese") }
}

/// Logique d'écran pure du lot IN4. Aucune règle métier : le serveur valide.
public enum InclusionAesh {
    /// Direction et référent (droit `accompagnement.gerer`) ; l'AESH garde « Mes élèves » (IN10a). Le serveur reste juge.
    public static let declaration = DeclarationModule(.inclusionAesh) { c in c.profil == .personnel && c.a(InclusionAesh.actionGestion) }

    /// `AAAA-MM-JJ`, le format de jour du serveur.
    public static func jourServeur(annee: Int, mois: Int, jour: Int) -> String {
        String(format: "%04d-%02d-%02d", annee, mois, jour)
    }

    /// Droit qui ouvre la gestion des accompagnements ; le serveur reste juge (un référent sans ce droit est aussi accepté).
    public static let actionGestion = "accompagnement.gerer"

    public static let types = ["individuelle", "mutualisee", "collective"]
    public static let natures = ["cours", "pause_meridienne"]
    public static let motifsFin = ["fin_notification", "depart_eleve", "changement_accompagnant", "fin_mission", "autre"]
    public static let plagesMax = 40
    public static let minutesMax = 3600
    public static let messageCoupure = "La connexion a échoué : l'envoi n'est peut-être pas parti. Rouvrez la liste pour le vérifier avant de recommencer."

    public static func libelleNature(_ nature: String) -> String {
        switch nature {
        case "cours": return "En cours"
        case "pause_meridienne": return "Pause méridienne"
        default: return nature
        }
    }

    public static func libelleMotifFin(_ motif: String) -> String {
        switch motif {
        case "fin_notification": return "Fin de la notification"
        case "depart_eleve": return "Départ de l'élève"
        case "changement_accompagnant": return "Changement d'accompagnant"
        case "fin_mission": return "Fin de mission"
        case "autre": return "Autre raison"
        default: return motif
        }
    }

    /// `HH:MM:00`, le format de plage du serveur.
    public static func heureServeur(heures: Int, minutes: Int) -> String {
        String(format: "%02d:%02d:00", heures, minutes)
    }

    /// 90 devient « 1 h 30 », 120 « 2 h », 45 « 45 min ».
    public static func libelleDuree(_ minutes: Int) -> String {
        let h = minutes / 60, m = minutes % 60
        if h == 0 { return "\(m) min" }
        if m == 0 { return "\(h) h" }
        return "\(h) h \(m < 10 ? "0" : "")\(m)"
    }

    /// `nil` : recevable. Les chevauchements entre plages de deux accompagnements sont signalés par le serveur (conflits).
    public static func erreurPlages(_ plages: [PlageAccompagnement]) -> String? {
        if plages.count > plagesMax { return "Quarante plages au plus." }
        for p in plages {
            if !natures.contains(p.nature) || !(1...7).contains(p.jourSemaine) { return "Une plage est incomplète." }
            if p.fin <= p.debut { return "La fin d'une plage doit suivre son début." }
        }
        return nil
    }

    /// Plages triées par jour puis par heure de début, pour l'affichage et l'envoi.
    public static func triees(_ plages: [PlageAccompagnement]) -> [PlageAccompagnement] {
        plages.sorted { ($0.jourSemaine, $0.debut, $0.fin) < ($1.jourSemaine, $1.debut, $1.fin) }
    }

    /// `nil` : recevable. Le serveur valide aussi la date de début et l'existence des personnes.
    public static func erreurAffectation(eleveId: String?, agentId: String?, type: String, minutes: Int?) -> String? {
        if eleveId == nil { return "Choisissez l'élève." }
        if agentId == nil { return "Choisissez l'accompagnant." }
        if !types.contains(type) { return "Choisissez le type d'accompagnement." }
        guard let minutes, (0...minutesMax).contains(minutes) else { return "Les minutes notifiées par semaine vont de 0 à \(minutesMax)." }
        return nil
    }

    public static func corpsAffectation(eleveId: String, agentId: String, type: String, minutes: Int, du: String?, temporaire: Bool) -> AffecterBody {
        AffecterBody(eleveId: eleveId, agentId: agentId, typeAccompagnement: type, minutesNotifiees: minutes,
                     du: du.flatMap { $0.isEmpty ? nil : $0 }, temporaire: temporaire)
    }

    public static func intentionAffectation(_ c: AffecterBody) -> String {
        "aesh-affecter:\(c.eleveId)\u{1F}\(c.agentId)\u{1F}\(c.typeAccompagnement)\u{1F}\(c.minutesNotifiees)\u{1F}\(c.du ?? "")\u{1F}\(c.temporaire)"
    }

    public static func intentionPlages(_ id: String, _ c: DefinirPlagesBody) -> String {
        "aesh-plages:\(id)\u{1F}" + c.plages.map { "\($0.nature)/\($0.jourSemaine)/\($0.debut)/\($0.fin)" }.joined(separator: ";")
    }

    public static func intentionFin(_ id: String, _ c: FinAccompagnementBody) -> String { "aesh-fin:\(id)\u{1F}\(c.motif)" }

    /// « Léa Durand — Accompagnement individuel ».
    public static func titre(_ a: AccompagnementVue) -> String { "\(a.prenom) \(a.nom)" }

    /// « Avec Mme Martin · 4 h notifiées, 3 h 30 planifiées · depuis le 01/09/2026 » ; `dateFr` met la date au format français.
    public static func detail(_ a: AccompagnementVue, dateFr: (String) -> String) -> String {
        var p = ["Avec \(a.agentNom)", "\(libelleDuree(a.minutesNotifiees)) notifiées, \(libelleDuree(a.minutesPlanifiees)) planifiées"]
        p.append(a.au.map { "du \(dateFr(a.du)) au \(dateFr($0))" } ?? "depuis le \(dateFr(a.du))")
        if a.temporaire { p.append("temporaire") }
        if let m = a.motifFin { p.append(libelleMotifFin(m)) }
        return p.joined(separator: " · ")
    }

    /// Écart entre les minutes notifiées et celles qui sont planifiées ; `nil` si tout est couvert.
    public static func alerteCouverture(minutesNotifiees: Int, minutesPlanifiees: Int) -> String? {
        let ecart = minutesNotifiees - minutesPlanifiees
        if ecart > 0 { return "Il manque \(libelleDuree(ecart)) par semaine par rapport à la notification." }
        if ecart < 0 { return "\(libelleDuree(-ecart)) de plus que la notification." }
        return nil
    }

    public static func alerteCouverture(_ s: SyntheseAccompagnement) -> String? {
        alerteCouverture(minutesNotifiees: s.minutesNotifiees, minutesPlanifiees: s.minutesPlanifiees)
    }

    /// « Le lundi de 8 h à 9 h 30 recoupe l'accompagnement de Hugo Martin. »
    public static func libelleConflit(_ c: ConflitPlage) -> String {
        let plage = PlageAccompagnement(nature: "cours", jourSemaine: c.jourSemaine, debut: c.debut, fin: c.fin)
        return "Le \(Inclusion.libellePlage(plage)) recoupe l'accompagnement de \(c.autreElevePrenom) \(c.autreEleveNom)."
    }
}
