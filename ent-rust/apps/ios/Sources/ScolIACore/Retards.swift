import Foundation

// MARK: Retards et billets d'entrée (socle 12, lot AS7a) : la vie scolaire enregistre une arrivée tardive
// Miroir de `Retards.kt`. Sources : `ent-db/src/assiduite_as7.rs` (`BilletEntree`, `RetardVue`), routes
// `/assiduite/retards`. Le serveur décide de tout (droit `localisation.poser`, correction des lignes d'appel, numéro de
// billet, minutes). Retards collectifs, annulation et retards répétés restent sur le web (D-003).

/// Un retard enregistré (`POST` et `GET /assiduite/retards`).
public struct RetardMobile: Codable, Identifiable, Equatable, Sendable {
    public let id: String
    public let eleveId: String
    public let eleveNom: String?
    public let jour: String
    public let arrivee: String
    public let minutes: Int
    public let motifCode: String
    public let motifLibelle: String?
    public let billet: String?
    public let compte: Bool?
    public let lignesCorrigees: Int?
    public let annule: Bool?

    public init(id: String, eleveId: String, eleveNom: String? = nil, jour: String, arrivee: String, minutes: Int, motifCode: String,
                motifLibelle: String? = nil, billet: String? = nil, compte: Bool? = true, lignesCorrigees: Int? = 0, annule: Bool? = false) {
        self.id = id; self.eleveId = eleveId; self.eleveNom = eleveNom; self.jour = jour; self.arrivee = arrivee; self.minutes = minutes
        self.motifCode = motifCode; self.motifLibelle = motifLibelle; self.billet = billet; self.compte = compte
        self.lignesCorrigees = lignesCorrigees; self.annule = annule
    }
}

/// Corps de `POST /assiduite/retards`.
public struct BilletEntreeBody: Codable, Equatable, Sendable {
    public let eleveId: String
    public let arrivee: String
    public let motifCode: String
    public let minutes: Int?

    public init(eleveId: String, arrivee: String, motifCode: String, minutes: Int? = nil) {
        self.eleveId = eleveId; self.arrivee = arrivee; self.motifCode = motifCode; self.minutes = minutes
    }
}

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur valide.
public enum Retards {
    /// Codes de motifs connus du serveur, dans l'ordre d'affichage.
    public static let motifs = ["transport", "medical", "famille", "reveil", "sans_motif", "autre"]

    public static let messageCoupure = "La connexion a échoué : le billet n'est peut-être pas enregistré. Ouvrez la liste des retards du jour avant de recommencer (un billet ne se rejoue pas tout seul)."

    public static func libelleMotif(_ code: String) -> String {
        switch code {
        case "transport": return "Transport"
        case "medical": return "Rendez-vous médical"
        case "famille": return "Raison familiale"
        case "reveil": return "Réveil"
        case "sans_motif": return "Sans motif donné"
        case "autre": return "Autre"
        default: return code
        }
    }

    /// « 8:20 », « 08:20 » ou « 08h20 » → `08:20:00` ; `nil` si l'heure n'existe pas.
    public static func heure(_ saisie: String) -> String? {
        let t = saisie.trimmingCharacters(in: .whitespaces)
        let morceaux = t.split(omittingEmptySubsequences: false, whereSeparator: { $0 == ":" || $0 == "h" || $0 == "H" })
        guard morceaux.count == 2,
              let h = Int(morceaux[0].trimmingCharacters(in: .whitespaces)), morceaux[0].count <= 2,
              morceaux[1].trimmingCharacters(in: .whitespaces).count == 2,
              let m = Int(morceaux[1].trimmingCharacters(in: .whitespaces)),
              (0...23).contains(h), (0...59).contains(m) else { return nil }
        return String(format: "%02d:%02d:00", h, m)
    }

    public static func erreurHeure(_ saisie: String) -> String? {
        heure(saisie) == nil ? "Heure d'arrivée au format 08:20." : nil
    }

    /// Minutes facultatives : 1 à 600 → valeur ; sinon `nil` (voir `erreurMinutes`).
    public static func minutes(_ saisie: String) -> Int? {
        guard let n = Int(saisie.trimmingCharacters(in: .whitespaces)), (1...600).contains(n) else { return nil }
        return n
    }

    public static func erreurMinutes(_ saisie: String) -> String? {
        saisie.trimmingCharacters(in: .whitespaces).isEmpty || minutes(saisie) != nil ? nil : "Les minutes de retard : un nombre de 1 à 600."
    }

    public static func corps(eleveId: String, arrivee: String, motif: String, minutes saisie: String) -> BilletEntreeBody {
        BilletEntreeBody(eleveId: eleveId, arrivee: heure(arrivee) ?? arrivee, motifCode: motif,
                         minutes: saisie.trimmingCharacters(in: .whitespaces).isEmpty ? nil : minutes(saisie))
    }

    /// « 08:20 » à partir de `08:20:00`.
    public static func heureCourte(_ h: String) -> String { String(h.prefix(5)) }

    public static func resume(_ r: RetardMobile) -> String {
        let motif = (r.motifLibelle?.isEmpty == false) ? r.motifLibelle! : libelleMotif(r.motifCode)
        let base = "\(heureCourte(r.arrivee)) · \(r.minutes) min · \(motif)"
        if let b = r.billet { return "\(base) · billet \(b)" }
        return base
    }

    public static func confirmation(_ r: RetardMobile) -> String {
        if let b = r.billet { return "Billet d'entrée \(b) enregistré (\(r.minutes) min)." }
        return "Retard enregistré (\(r.minutes) min)."
    }
}

// MARK: Appels

public extension ApiClient {
    func enregistrerBilletEntree(_ corps: BilletEntreeBody) async throws -> RetardMobile {
        try decoder(try await envoyer("POST", "/assiduite/retards", corps: try Self.encodeur.encode(corps), cle: nil))
    }

    /// Retards d'aujourd'hui (lecture : `appel.verifier` ; un refus 403 est dit à l'écran).
    func retardsDuJour() async throws -> [RetardMobile] { try await get("/assiduite/retards") }
}
