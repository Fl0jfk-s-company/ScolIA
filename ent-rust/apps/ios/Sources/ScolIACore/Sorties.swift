import Foundation

// Sorties et voyages, côté famille et élève (socle 42 : voyages), miroir de `Sorties.kt`.
// Source : `ent-db/src/voyages_repo.rs` (`VoyageFamille`), `GET /voyages/famille` : les sorties ouvertes, prêtes, en cours
// ou rentrées où un enfant du compte est inscrit. **Lecture seule** : l'inscription, les autorisations signées et les
// paiements se font sur le web (D-003). Le serveur juge qui peut lire. Rien en cache hors ligne.

/// Une sortie vue par la famille : une ligne par enfant inscrit.
public struct SortieFamille: Decodable, Equatable, Sendable {
    public let sortieId: String
    public let titre: String
    /// Instants UTC (ISO 8601).
    public let debut: String
    public let fin: String
    public let destination: String
    public let destinationLibelle: String?
    public let pointRendezVous: String?
    public let etat: String
    public let enfantPrenom: String
    public let etatParticipant: String
    public init(sortieId: String, titre: String, debut: String, fin: String, destination: String = "proximite", destinationLibelle: String? = nil, pointRendezVous: String? = nil, etat: String, enfantPrenom: String, etatParticipant: String) {
        self.sortieId = sortieId; self.titre = titre; self.debut = debut; self.fin = fin; self.destination = destination
        self.destinationLibelle = destinationLibelle; self.pointRendezVous = pointRendezVous; self.etat = etat
        self.enfantPrenom = enfantPrenom; self.etatParticipant = etatParticipant
    }
    enum CodingKeys: String, CodingKey { case sortieId, titre, debut, fin, destination, destinationLibelle, pointRendezVous, etat, enfantPrenom, etatParticipant }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        sortieId = try c.decode(String.self, forKey: .sortieId)
        titre = try c.decode(String.self, forKey: .titre)
        debut = try c.decode(String.self, forKey: .debut)
        fin = try c.decode(String.self, forKey: .fin)
        destination = try c.decodeIfPresent(String.self, forKey: .destination) ?? "proximite"
        destinationLibelle = try c.decodeIfPresent(String.self, forKey: .destinationLibelle)
        pointRendezVous = try c.decodeIfPresent(String.self, forKey: .pointRendezVous)
        etat = try c.decode(String.self, forKey: .etat)
        enfantPrenom = try c.decode(String.self, forKey: .enfantPrenom)
        etatParticipant = try c.decode(String.self, forKey: .etatParticipant)
    }
}

extension SortieFamille: Identifiable {
    public var id: String { "\(sortieId)-\(enfantPrenom)" }
}

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur décide.
public enum Sorties {
    public static let prefixeChemins = "/voyages/"

    public static let mentionWeb = "L'inscription, les autorisations signées et les paiements se font sur le web."

    private static func instant(_ iso: String) -> Date? {
        let avecFraction = ISO8601DateFormatter()
        avecFraction.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        if let d = avecFraction.date(from: iso) { return d }
        let simple = ISO8601DateFormatter()
        simple.formatOptions = [.withInternetDateTime]
        return simple.date(from: iso)
    }

    private static func formateur(_ motif: String) -> DateFormatter {
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.timeZone = TimeZone(identifier: "Europe/Paris")
        f.dateFormat = motif
        return f
    }

    /// « 18/06/2026 à 08:30 » (heure de Paris) ; la chaîne d'origine si elle est illisible.
    public static func dateHeure(_ iso: String) -> String {
        guard let d = instant(iso) else { return iso }
        return "\(formateur("dd/MM/yyyy").string(from: d)) à \(formateur("HH:mm").string(from: d))"
    }

    /// Une journée : « 18/06/2026 de 08:30 à 17:00 » ; sinon « Du 18/06/2026 à 08:00 au 20/06/2026 à 18:00 ».
    public static func periode(_ debut: String, _ fin: String) -> String {
        guard let d = instant(debut), let f = instant(fin) else { return "\(dateHeure(debut)) → \(dateHeure(fin))" }
        let jour = formateur("dd/MM/yyyy")
        let heure = formateur("HH:mm")
        if jour.string(from: d) == jour.string(from: f) {
            return "\(jour.string(from: d)) de \(heure.string(from: d)) à \(heure.string(from: f))"
        }
        return "Du \(dateHeure(debut)) au \(dateHeure(fin))"
    }

    public static func libelleDestination(_ d: String) -> String {
        switch d {
        case "proximite": return "Sortie de proximité"
        case "france": return "En France"
        case "frontalier": return "Pays frontalier"
        case "etranger": return "À l'étranger"
        default: return d
        }
    }

    public static func libelleEtatSortie(_ e: String) -> String {
        switch e {
        case "ouverte": return "Inscriptions ouvertes"
        case "prete": return "Prête au départ"
        case "en_cours": return "En cours"
        case "rentree": return "Rentrée"
        default: return e
        }
    }

    public static func libelleParticipant(_ e: String) -> String {
        switch e {
        case "inscrit": return "Inscrit"
        case "liste_attente": return "Sur liste d'attente"
        case "pret": return "Prêt pour le départ"
        case "bloque": return "Dossier à compléter"
        case "parti": return "Parti"
        case "absent_depart": return "Absent au départ"
        case "rentre": return "Rentré"
        case "remis": return "Remis à la famille"
        case "parti_seul_autorise": return "Rentre seul (autorisé)"
        case "exclu_disciplinaire": return "Exclu de la sortie"
        default: return e
        }
    }

    /// Par date de départ, puis par prénom (ordre stable à égalité).
    public static func ordonner(_ l: [SortieFamille]) -> [SortieFamille] {
        l.enumerated().sorted { a, b in
            let da = instant(a.element.debut) ?? Date(timeIntervalSince1970: 0)
            let db = instant(b.element.debut) ?? Date(timeIntervalSince1970: 0)
            if da != db { return da < db }
            if a.element.enfantPrenom != b.element.enfantPrenom { return a.element.enfantPrenom < b.element.enfantPrenom }
            return a.offset < b.offset
        }.map(\.element)
    }

    /// Titre de la ligne : « Titre — Prénom ».
    public static func titre(_ s: SortieFamille) -> String { "\(s.titre) — \(s.enfantPrenom)" }

    /// Période, destination et état de la sortie, en une ligne.
    public static func detail(_ s: SortieFamille) -> String {
        let libre = s.destinationLibelle?.trimmingCharacters(in: .whitespaces) ?? ""
        let lieu = libre.isEmpty ? libelleDestination(s.destination) : libre
        return "\(periode(s.debut, s.fin)) · \(lieu) · \(libelleEtatSortie(s.etat))"
    }

    /// Rendez-vous et situation de l'enfant, en lignes courtes.
    public static func complements(_ s: SortieFamille) -> [String] {
        var r: [String] = []
        if let p = s.pointRendezVous?.trimmingCharacters(in: .whitespaces), !p.isEmpty { r.append("Rendez-vous : \(p)") }
        if s.destination != "proximite" { r.append(libelleDestination(s.destination)) }
        r.append("\(s.enfantPrenom) : \(libelleParticipant(s.etatParticipant))")
        return r
    }
}

public extension ApiClient {
    /// `GET /voyages/famille` : les sorties des enfants du compte (ou de l'élève lui-même).
    func sortiesFamille() async throws -> [SortieFamille] { try await get("/voyages/famille") }
}

// MARK: - Module (registre)

extension Module {
    /// Sorties et voyages (socle 42) : sorties où l'enfant est inscrit ; lecture, pour les élèves et les familles.
    public static let sorties = Module(id: "sorties", titre: "Sorties et voyages", ordre: 270, symbole: "bus")
}

extension DeclarationModule {
    public static let sorties = DeclarationModule(.sorties) { $0.profil == .famille || $0.profil == .eleve }
}
