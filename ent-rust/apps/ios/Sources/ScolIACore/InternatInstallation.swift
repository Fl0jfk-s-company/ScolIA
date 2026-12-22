import Foundation

// « Internat : installation et bilan » (socle 41, côté famille), miroir d'`InternatInstallation.kt` : réserver, déplacer ou
// annuler le créneau d'installation de l'interne à la rentrée, et lire le bilan de la semaine publié par l'internat.
// Sources : `ent-types/src/internat_rentree.rs` et `internat_bilan.rs` ; routes `GET /internat/installation/famille`,
// `POST /internat/installation/reservations`, `POST /internat/installation/reservations/{id}/annuler`,
// `GET /internat/bilans/famille?eleve_id=`. Le serveur juge tout (lien, fenêtre ouverte, places, créneau passé, un seul
// créneau par enfant) ; l'appli ne calcule aucune règle. Rien en cache hors ligne. Les vœux de cohabitation et les
// séparations restent sur le web.

public struct CreneauInstallation: Decodable, Equatable, Sendable, Identifiable {
    public var id: String { "\(jour) \(debut)" }
    public let jour: String
    public let debut: String
    public let fin: String
    public let places: Int?
    public let restantes: Int?
    public init(jour: String, debut: String, fin: String, places: Int? = 0, restantes: Int? = 0) {
        self.jour = jour; self.debut = debut; self.fin = fin; self.places = places; self.restantes = restantes
    }
}

public struct CreneauxInstallation: Decodable, Equatable, Sendable {
    public let campagneId: String
    public let titre: String
    public let lieu: String?
    public let ouverte: Bool?
    public let ouverteDu: String?
    public let ouverteAu: String?
    public let creneaux: [CreneauInstallation]?
    public init(campagneId: String, titre: String, lieu: String? = nil, ouverte: Bool? = false, ouverteDu: String? = nil, ouverteAu: String? = nil, creneaux: [CreneauInstallation]? = []) {
        self.campagneId = campagneId; self.titre = titre; self.lieu = lieu; self.ouverte = ouverte
        self.ouverteDu = ouverteDu; self.ouverteAu = ouverteAu; self.creneaux = creneaux
    }
}

public struct ReservationInstallation: Decodable, Equatable, Sendable, Identifiable {
    public let id: String
    public let campagneId: String
    public let eleveId: String
    public let jour: String
    public let debut: String
    public let fin: String
    /// `confirmee` ou `annulee`.
    public let statut: String
    public let parLInternat: Bool?
    public init(id: String, campagneId: String, eleveId: String, jour: String, debut: String, fin: String, statut: String, parLInternat: Bool? = false) {
        self.id = id; self.campagneId = campagneId; self.eleveId = eleveId; self.jour = jour; self.debut = debut
        self.fin = fin; self.statut = statut; self.parLInternat = parLInternat
    }
}

public struct InstallationFamille: Decodable, Equatable, Sendable, Identifiable {
    public let eleveId: String
    public let prenom: String
    public let creneaux: CreneauxInstallation
    public let reservation: ReservationInstallation?
    public var id: String { eleveId }
    public init(eleveId: String, prenom: String, creneaux: CreneauxInstallation, reservation: ReservationInstallation? = nil) {
        self.eleveId = eleveId; self.prenom = prenom; self.creneaux = creneaux; self.reservation = reservation
    }
}

/// Corps de `POST /internat/installation/reservations` : le POST vaut confirmation (jamais un GET qui confirme).
public struct ReservationInstallationSaisie: Encodable, Equatable, Sendable {
    public let campagneId: String
    public let eleveId: String
    public let jour: String
    public let debut: String
    public init(campagneId: String, eleveId: String, jour: String, debut: String) {
        self.campagneId = campagneId; self.eleveId = eleveId; self.jour = jour; self.debut = debut
    }
}

public struct LigneBilanPublie: Decodable, Equatable, Sendable {
    /// `nuits`, `absence`, `retard`, `fait_publie` ou `sortie_a_venir`.
    public let nature: String
    public let texte: String
    public init(nature: String, texte: String) { self.nature = nature; self.texte = texte }
}

public struct BilanInternatPublie: Decodable, Equatable, Sendable, Identifiable {
    public let id: String
    public let semaineDu: String
    public let publieLe: String?
    public let lignes: [LigneBilanPublie]?
    public init(id: String, semaineDu: String, publieLe: String? = nil, lignes: [LigneBilanPublie]? = []) {
        self.id = id; self.semaineDu = semaineDu; self.publieLe = publieLe; self.lignes = lignes
    }
}

public extension Module {
    static let internatInstallation = Module(id: "internatInstallation", titre: "Internat : installation et bilan", ordre: 178, symbole: "bed.double.circle")
}

public extension ApiClient {
    /// Pour chaque enfant interne : créneaux restants de la campagne et réservation (lien parent-enfant jugé par le serveur).
    func installationsFamille() async throws -> [InstallationFamille] { try await get(InternatInstallation.cheminInstallation) }

    /// Réserve (ou déplace) le créneau d'un enfant. `cle` : clé d'idempotence de l'intention, rejouée en cas de doute.
    func reserverInstallation(_ corps: ReservationInstallationSaisie, cle: String? = nil) async throws -> ReservationInstallation {
        try decoder(try await envoyer("POST", InternatInstallation.cheminReservations, corps: try Self.encodeur.encode(corps), cle: cle))
    }

    /// Annule une réservation d'installation (rejouable sans effet).
    func annulerInstallation(_ id: String, cle: String? = nil) async throws -> ReservationInstallation {
        try decoder(try await envoyer("POST", InternatInstallation.cheminAnnuler(id), corps: Data("{}".utf8), cle: cle))
    }

    /// Bilans de la semaine publiés pour un enfant.
    func bilansInternatFamille(_ eleveId: String) async throws -> [BilanInternatPublie] { try await get(InternatInstallation.cheminBilans(eleveId)) }
}

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur décide.
public enum InternatInstallation {
    public static let declaration = DeclarationModule(.internatInstallation) { $0.profil == .famille }

    public static let cheminInstallation = "/internat/installation/famille"
    public static let cheminReservations = "/internat/installation/reservations"
    public static let racineBilans = "/internat/bilans/famille"

    public static let aucuneInstallation = "Aucun créneau d'installation n'est proposé pour le moment."
    public static let aucunBilan = "Aucun bilan de la semaine n'a encore été publié."
    public static let fenetreFermee = "La réservation des créneaux n'est pas ouverte."
    public static let complet = "Aucun créneau libre : contactez l'internat."
    public static let mentionWeb = "Les demandes de séparation et l'acceptation de chambre se gèrent sur le web."
    public static let reserve = "Le créneau est réservé."
    public static let annule = "La réservation est annulée."

    public static func cheminAnnuler(_ id: String) -> String { "\(cheminReservations)/\(seg(id))/annuler" }

    public static func cheminBilans(_ eleveId: String) -> String { "\(racineBilans)?eleve_id=\(seg(eleveId))" }

    /// `09:00:00` ou `09:00` → `9 h 00` ; une heure illisible est rendue telle quelle.
    public static func heure(_ h: String) -> String {
        let p = h.split(separator: ":", omittingEmptySubsequences: false)
        guard p.count >= 2, let hh = Int(p[0]), let mm = Int(p[1]), (0...23).contains(hh), (0...59).contains(mm) else { return h }
        return "\(hh) h " + (mm < 10 ? "0\(mm)" : "\(mm)")
    }

    /// « de 9 h 00 à 9 h 30 ».
    public static func plage(_ debut: String, _ fin: String) -> String { "de \(heure(debut)) à \(heure(fin))" }

    /// « Lundi 31 août, de 9 h 00 à 9 h 30 ».
    public static func libelleCreneau(_ c: CreneauInstallation) -> String { "\(Cantine.libelleJour(c.jour)), \(plage(c.debut, c.fin))" }

    public static func libelleReservation(_ r: ReservationInstallation) -> String { "\(Cantine.libelleJour(r.jour)), \(plage(r.debut, r.fin))" }

    /// Seule une réservation confirmée est active (et donc annulable).
    public static func active(_ r: ReservationInstallation?) -> Bool { r?.statut == "confirmee" }

    /// Chronologique (jour, puis heure) ; ordre stable.
    public static func ordonner(_ l: [CreneauInstallation]) -> [CreneauInstallation] {
        l.sorted { a, b in a.jour != b.jour ? a.jour < b.jour : a.debut < b.debut }
    }

    /// Créneaux libres, proposés seulement si la fenêtre est ouverte ; le serveur reste juge.
    public static func proposables(_ i: InstallationFamille) -> [CreneauInstallation] {
        guard i.creneaux.ouverte == true else { return [] }
        return ordonner((i.creneaux.creneaux ?? []).filter { ($0.restantes ?? 0) > 0 })
    }

    /// Le créneau choisi est déjà celui de l'enfant.
    public static func estLeSien(_ i: InstallationFamille, _ c: CreneauInstallation) -> Bool {
        guard active(i.reservation), let r = i.reservation else { return false }
        return r.jour == c.jour && r.debut == c.debut
    }

    /// Phrase d'état d'un enfant : réservé, à réserver, fermé ou complet.
    public static func etat(_ i: InstallationFamille) -> String {
        if active(i.reservation), let r = i.reservation {
            return "Installation de \(i.prenom) : \(libelleReservation(r))" + (r.parLInternat == true ? " (réservé par l'internat)." : ".")
        }
        if i.creneaux.ouverte != true { return fenetreFermee }
        if proposables(i).isEmpty { return complet }
        return "Choisissez un créneau pour l'installation de \(i.prenom)."
    }

    /// Les enfants dont la campagne est ouverte ou déjà réservée d'abord, puis par prénom (ordre stable).
    public static func trier(_ l: [InstallationFamille]) -> [InstallationFamille] {
        func actif(_ i: InstallationFamille) -> Bool { i.creneaux.ouverte == true || active(i.reservation) }
        return l.sorted { a, b in
            if actif(a) != actif(b) { return actif(a) }
            if a.prenom != b.prenom { return a.prenom < b.prenom }
            return a.eleveId < b.eleveId
        }
    }

    public static func libelleNature(_ n: String) -> String {
        switch n {
        case "nuits": return "Nuits"
        case "absence": return "Absences"
        case "retard": return "Retards"
        case "fait_publie": return "Vie à l'internat"
        case "sortie_a_venir": return "Sortie à venir"
        default: return "Information"
        }
    }

    /// « Semaine du 07/09/2026 ».
    public static func titreBilan(_ b: BilanInternatPublie) -> String { "Semaine du \(Internat.date(b.semaineDu))" }

    /// La semaine la plus récente d'abord ; à égalité, par identifiant.
    public static func ordonnerBilans(_ l: [BilanInternatPublie]) -> [BilanInternatPublie] {
        l.sorted { a, b in a.semaineDu != b.semaineDu ? a.semaineDu > b.semaineDu : a.id < b.id }
    }

    public static func intention(_ verbe: String, _ cle: String) -> String { "internat-installation-\(verbe):\(cle)" }

    /// Intentions sœurs d'un enfant : un succès oublie aussi les clés gardées d'un autre créneau (sinon A, B puis A rejouerait l'ancienne réponse).
    public static func familleReserver(_ eleveId: String) -> String { "internat-installation-reserver:\(eleveId):" }

    /// Ce que l'annulation entraîne : fenêtre fermée, la famille ne pourra plus réserver (le serveur refuse).
    public static func consequenceAnnulation(_ i: InstallationFamille) -> String {
        i.creneaux.ouverte == true ? "Vous pourrez choisir un autre créneau si des places restent." : "Vous ne pourrez plus réserver : contactez l'internat."
    }

    public static func intentionReserver(_ s: ReservationInstallationSaisie) -> String { intention("reserver", "\(s.eleveId):\(s.jour):\(s.debut)") }
}
