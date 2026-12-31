import Foundation

/// Réinscription des familles (inscriptions, socle 3, lots I3 à I5), miroir de `Reinscription.kt` : le responsable connecté
/// voit le dossier de réinscription de chacun de ses enfants quand la campagne est ouverte, le **confirme** (avec le
/// régime souhaité) ou **annonce le départ** de l'enfant, chaque geste après confirmation. Le serveur décide de tout
/// (autorité parentale, campagne ouverte, état du dossier) ; la préinscription publique, le dépôt de pièces, la banque
/// et le mandat restent sur le web (D-003). Aucune donnée gardée hors ligne (dossier d'élève).
public extension Module {
    static let reinscription = Module(id: "reinscription", titre: "Réinscription", ordre: 181, symbole: "checkmark.seal")
}

public enum Reinscription {
    public static let declaration = DeclarationModule(.reinscription) { c in c.profil == .famille }

    public static let motifMax = 1000
    public static let actionConfirmer = "confirmer"
    public static let actionDepart = "annoncer_depart"
    public static let actionAnnulerDepart = "annuler_depart"

    public static let messageCoupure = "Le geste n'est peut-être pas parti. Réessayez : il ne sera pas enregistré deux fois."

    /// Régimes proposés, dans l'ordre d'affichage (`nil` : garder le régime actuel).
    public static let regimes: [(code: String?, libelle: String)] = [
        (nil, "Garder le régime actuel"),
        ("externe", "Externe"),
        ("demi_pension", "Demi-pensionnaire"),
        ("interne", "Interne"),
    ]

    public static func libelleRegime(_ code: String?) -> String {
        switch code {
        case "externe"?: return "Externe"
        case "demi_pension"?: return "Demi-pensionnaire"
        case "interne"?: return "Interne"
        default: return "Non précisé"
        }
    }

    public static func libelleStatut(_ statut: String) -> String {
        switch statut {
        case "brouillon": return "À confirmer"
        case "deposee": return "Confirmée, en cours d'examen"
        case "en_instruction": return "En cours d'instruction"
        case "incomplet": return "Incomplet"
        case "liste_attente": return "Liste d'attente"
        case "admis": return "Admis"
        case "refuse": return "Refusé"
        case "validee": return "Réinscription validée"
        case "desistement", "non_reinscription_famille": return "Départ annoncé"
        default: return "En cours"
        }
    }

    public static func peutConfirmer(_ d: DossierReinscription) -> Bool { d.actions.contains(actionConfirmer) }
    /// Déjà confirmée : le geste restant ne change que le régime.
    public static func libelleConfirmer(_ d: DossierReinscription) -> String { d.statut == "deposee" ? "Changer le régime" : "Confirmer la réinscription" }

    public static func peutAnnoncerDepart(_ d: DossierReinscription) -> Bool { d.actions.contains(actionDepart) }

    public static func peutAnnulerDepart(_ d: DossierReinscription) -> Bool { d.actions.contains(actionAnnulerDepart) }

    public static func titre(_ d: DossierReinscription) -> String {
        [d.eleve.prenom, d.eleve.nom].filter { !$0.isEmpty }.joined(separator: " ")
    }

    /// Campagne, état et référence : `Réinscription 2027-2028 · À confirmer · ADM-2026-0142`.
    public static func detail(_ d: DossierReinscription) -> String {
        var p: [String] = []
        if !d.campagneLibelle.isEmpty { p.append(d.campagneLibelle) }
        p.append(libelleStatut(d.statut))
        if !d.reference.isEmpty { p.append(d.reference) }
        return p.joined(separator: " · ")
    }

    /// `2026-10-05` devient `05/10/2026` ; illisible : rendu tel quel.
    public static func jour(_ iso: String) -> String {
        let p = iso.prefix(10).split(separator: "-")
        return p.count == 3 ? "\(p[2])/\(p[1])/\(p[0])" : iso
    }

    public static func echeance(_ d: DossierReinscription) -> String? {
        d.echeanceFamille.map { "À confirmer avant le \(jour($0))" }
    }

    /// Pièces encore attendues, en clair (le dépôt de pièces se fait sur le web).
    public static func piecesAttendues(_ d: DossierReinscription) -> [String] {
        d.pieces.filter { $0.obligatoire && ($0.statut == "attendue" || $0.statut == "refusee") }.map { p in
            if let m = p.motifRefus, !m.isEmpty { return "\(p.libelle) (refusée : \(m))" }
            return p.libelle
        }
    }

    public static func confirmation(_ d: DossierReinscription, regime: String?) -> String {
        let r = regime.map { " en régime « \(libelleRegime($0)) »" } ?? ""
        return "Confirmer la réinscription de \(titre(d))\(r) ? L'établissement en sera informé."
    }

    public static func confirmationDepart(_ d: DossierReinscription) -> String {
        "Annoncer que \(titre(d)) ne sera pas réinscrit(e) ? L'établissement en sera informé et le motif lui sera transmis."
    }

    /// Motif nettoyé (espaces de bord retirés) ; `nil` s'il est vide ou trop long.
    public static func motif(_ saisie: String) -> String? {
        let t = saisie.trimmingCharacters(in: .whitespacesAndNewlines)
        return t.isEmpty || t.count > motifMax ? nil : t
    }

    public static func erreurMotif(_ saisie: String) -> String? {
        let t = saisie.trimmingCharacters(in: .whitespacesAndNewlines)
        if t.isEmpty { return "Dites en quelques mots pourquoi." }
        if t.count > motifMax { return "\(motifMax) caractères au plus." }
        return nil
    }

    /// Date ISO d'une saisie `jj/mm/aaaa`, ou `nil` si vide ou illisible (une date impossible comme 31/02 est refusée).
    public static func dateIso(_ saisie: String) -> String? {
        let p = saisie.trimmingCharacters(in: .whitespaces).split(separator: "/", omittingEmptySubsequences: false)
        guard p.count == 3, p[0].count == 2, p[1].count == 2, p[2].count == 4,
              let j = Int(p[0]), let m = Int(p[1]), let a = Int(p[2]) else { return nil }
        var cal = Calendar(identifier: .gregorian)
        cal.timeZone = TimeZone(identifier: "UTC")!
        guard let d = cal.date(from: DateComponents(year: a, month: m, day: j)) else { return nil }
        let c = cal.dateComponents([.year, .month, .day], from: d)
        guard c.year == a, c.month == m, c.day == j else { return nil }
        return String(format: "%04d-%02d-%02d", a, m, j)
    }

    /// Vide, ou une vraie date `jj/mm/aaaa`.
    public static func dateValide(_ saisie: String) -> Bool {
        saisie.trimmingCharacters(in: .whitespaces).isEmpty || dateIso(saisie) != nil
    }

    public static func erreurDate(_ saisie: String) -> String? {
        dateValide(saisie) ? nil : "Écrivez la date comme 05/07/2027, ou laissez vide."
    }

    /// Corps de `POST .../depart` ; `nil` si la saisie est invalide.
    public static func corpsDepart(motif saisi: String, date: String) -> CorpsDepart? {
        guard let m = motif(saisi), dateValide(date) else { return nil }
        return CorpsDepart(motif: m, dateDepart: date.trimmingCharacters(in: .whitespaces).isEmpty ? nil : dateIso(date))
    }

    /// Pages au plus pour une pièce (le serveur les assemble en un seul document).
    public static let pagesMax = 10
    /// Taille maximale de l'envoi, avant encodage.
    public static let octetsMax = 20 * 1024 * 1024

    /// La famille peut déposer un fichier tant que la pièce n'est ni acceptée, ni dispensée, ni reprise.
    public static func aDeposer(_ p: PieceADeposer) -> Bool { ["attendue", "refusee", "deposee"].contains(p.statut) }

    public static func etatPiece(_ p: PieceADeposer) -> String {
        switch p.statut {
        case "attendue": return "À fournir"
        case "deposee": return p.fichierEtat == "infectee" || p.fichierEtat == "rejetee" ? "Fichier illisible : envoyez-le à nouveau" : "Envoyée, en attente de vérification"
        case "refusee":
            if let m = p.motifRefus, !m.isEmpty { return "Refusée : \(m)" }
            return "Refusée : envoyez-la à nouveau"
        case "acceptee", "reprise": return "Acceptée"
        case "dispensee": return "Non demandée"
        default: return "En cours"
        }
    }

    /// Corps du dépôt ; `nil` s'il n'y a aucune page, s'il y en a trop, ou si l'envoi est trop lourd.
    public static func corpsDepot(_ pages: [Data]) -> DepotFichiers? {
        if pages.isEmpty || pages.count > pagesMax || pages.contains(where: { $0.isEmpty }) || pages.reduce(0, { $0 + $1.count }) > octetsMax { return nil }
        return DepotFichiers(fichiers: pages.map { $0.base64EncodedString() })
    }

    public static func erreurPages(_ pages: [Data]) -> String? {
        if pages.isEmpty { return "Ajoutez au moins une page." }
        if pages.count > pagesMax { return "\(pagesMax) pages au plus." }
        return corpsDepot(pages) == nil ? "Ces photos sont trop lourdes pour être envoyées ensemble." : nil
    }

    public static func intentionConfirmer(_ id: String, regime: String?) -> String { "reinscription-confirmer:\(id):\(regime ?? "-")" }

    public static func intentionDepart(_ c: CorpsDepart, id: String) -> String { "reinscription-depart:\(id):\(c.dateDepart ?? "-")|\(c.motif)" }

    public static func resultatConfirme(_ d: DossierReinscription) -> String { "Réinscription de \(titre(d)) confirmée." }

    public static func confirmationRetour(_ d: DossierReinscription) -> String { "L'établissement sera prévenu que \(titre(d)) reste. La réinscription reste à confirmer." }

    public static func resultatRetour(_ d: DossierReinscription) -> String { "Annonce de départ de \(titre(d)) annulée." }

    public static func resultatDepart(_ d: DossierReinscription) -> String { "Départ de \(titre(d)) annoncé à l'établissement." }
}

// MARK: - Réinscription (inscriptions, socle 3)
// Source : `ent-types/src/inscriptions.rs` (`DossierDto`, `ConfirmationReinscriptionBody`, `DepartBody`).

public struct EleveReinscription: Codable, Equatable, Sendable {
    public let nom: String
    public let prenom: String
    public let regimeDemande: String?
    public init(nom: String = "", prenom: String = "", regimeDemande: String? = nil) {
        self.nom = nom; self.prenom = prenom; self.regimeDemande = regimeDemande
    }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        nom = try c.decodeIfPresent(String.self, forKey: .nom) ?? ""
        prenom = try c.decodeIfPresent(String.self, forKey: .prenom) ?? ""
        regimeDemande = try c.decodeIfPresent(String.self, forKey: .regimeDemande)
    }
}

public struct PieceReinscription: Codable, Equatable, Sendable {
    public let code: String
    public let libelle: String
    public let obligatoire: Bool
    public let statut: String
    public let motifRefus: String?
    public init(code: String = "", libelle: String = "", obligatoire: Bool = false, statut: String = "", motifRefus: String? = nil) {
        self.code = code; self.libelle = libelle; self.obligatoire = obligatoire; self.statut = statut; self.motifRefus = motifRefus
    }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        code = try c.decodeIfPresent(String.self, forKey: .code) ?? ""
        libelle = try c.decodeIfPresent(String.self, forKey: .libelle) ?? ""
        obligatoire = try c.decodeIfPresent(Bool.self, forKey: .obligatoire) ?? false
        statut = try c.decodeIfPresent(String.self, forKey: .statut) ?? ""
        motifRefus = try c.decodeIfPresent(String.self, forKey: .motifRefus)
    }
}

/// Une pièce demandée pour le dossier, avec l'état de ce qui a été envoyé.
public struct PieceADeposer: Codable, Equatable, Sendable {
    public let code: String
    public let libelle: String
    public let consigne: String?
    public let statut: String
    public let fichierEtat: String?
    public let motifRefus: String?
    public init(code: String = "", libelle: String = "", consigne: String? = nil, statut: String = "", fichierEtat: String? = nil, motifRefus: String? = nil) {
        self.code = code; self.libelle = libelle; self.consigne = consigne; self.statut = statut; self.fichierEtat = fichierEtat; self.motifRefus = motifRefus
    }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        code = try c.decodeIfPresent(String.self, forKey: .code) ?? ""
        libelle = try c.decodeIfPresent(String.self, forKey: .libelle) ?? ""
        consigne = try c.decodeIfPresent(String.self, forKey: .consigne)
        statut = try c.decodeIfPresent(String.self, forKey: .statut) ?? ""
        fichierEtat = try c.decodeIfPresent(String.self, forKey: .fichierEtat)
        motifRefus = try c.decodeIfPresent(String.self, forKey: .motifRefus)
    }
}

public struct DepotFichiers: Codable, Equatable, Sendable {
    public let fichiers: [String]
    public init(fichiers: [String]) { self.fichiers = fichiers }
}

public struct DepotPieceInscription: Codable, Equatable, Sendable {
    public let code: String
    public let statut: String
}

public struct FermetureReinscription: Codable, Equatable, Sendable {
    public let motifPublic: String
    public let contactUrgence: String?
    public init(motifPublic: String = "", contactUrgence: String? = nil) { self.motifPublic = motifPublic; self.contactUrgence = contactUrgence }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        motifPublic = try c.decodeIfPresent(String.self, forKey: .motifPublic) ?? ""
        contactUrgence = try c.decodeIfPresent(String.self, forKey: .contactUrgence)
    }
}

/// Le dossier de réinscription d'un enfant, tel que le voit son responsable.
public struct DossierReinscription: Codable, Identifiable, Equatable, Sendable {
    public let id: String
    public let campagneLibelle: String
    public let statut: String
    public let eleve: EleveReinscription
    public let pieces: [PieceReinscription]
    public let decisionMotif: String?
    /// Gestes permis à ce lecteur : `confirmer`, `annoncer_depart`.
    public let actions: [String]
    public let reference: String
    public let echeanceFamille: String?
    public let fermeture: FermetureReinscription?

    public init(id: String, campagneLibelle: String = "", statut: String = "", eleve: EleveReinscription = EleveReinscription(), pieces: [PieceReinscription] = [],
                decisionMotif: String? = nil, actions: [String] = [], reference: String = "", echeanceFamille: String? = nil, fermeture: FermetureReinscription? = nil) {
        self.id = id; self.campagneLibelle = campagneLibelle; self.statut = statut; self.eleve = eleve; self.pieces = pieces
        self.decisionMotif = decisionMotif; self.actions = actions; self.reference = reference
        self.echeanceFamille = echeanceFamille; self.fermeture = fermeture
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        campagneLibelle = try c.decodeIfPresent(String.self, forKey: .campagneLibelle) ?? ""
        statut = try c.decodeIfPresent(String.self, forKey: .statut) ?? ""
        eleve = try c.decodeIfPresent(EleveReinscription.self, forKey: .eleve) ?? EleveReinscription()
        pieces = try c.decodeIfPresent([PieceReinscription].self, forKey: .pieces) ?? []
        decisionMotif = try c.decodeIfPresent(String.self, forKey: .decisionMotif)
        actions = try c.decodeIfPresent([String].self, forKey: .actions) ?? []
        reference = try c.decodeIfPresent(String.self, forKey: .reference) ?? ""
        echeanceFamille = try c.decodeIfPresent(String.self, forKey: .echeanceFamille)
        fermeture = try c.decodeIfPresent(FermetureReinscription.self, forKey: .fermeture)
    }
}

/// Corps de `POST .../confirmer` : `regime` absent = garder le régime actuel.
public struct CorpsConfirmation: Codable, Equatable, Sendable {
    public let regime: String?
    public init(regime: String? = nil) { self.regime = regime }
}

/// Corps de `POST .../depart` : motif obligatoire, date facultative.
public struct CorpsDepart: Codable, Equatable, Sendable {
    public let motif: String
    public let dateDepart: String?
    public init(motif: String, dateDepart: String? = nil) { self.motif = motif; self.dateDepart = dateDepart }
}

public extension ApiClient {
    // MARK: Réinscription (inscriptions, socle 3)

    /// Dossiers de réinscription ouverts pour mes enfants (responsable avec autorité parentale).
    func reinscriptions() async throws -> [DossierReinscription] { try await get("/inscriptions/famille/reinscriptions") }

    /// Confirme la réinscription ; `regime` : `externe`, `demi_pension`, `interne` ou `nil` (régime actuel).
    func confirmerReinscription(_ id: String, regime: String?, cle: String? = nil) async throws -> DossierReinscription {
        try decoder(try await envoyer("POST", "/inscriptions/famille/reinscriptions/\(seg(id))/confirmer", corps: try Self.encodeur.encode(CorpsConfirmation(regime: regime)), cle: cle))
    }

    /// Annonce que l'enfant ne sera pas réinscrit (motif obligatoire, date facultative).
    func annoncerDepart(_ id: String, _ corps: CorpsDepart, cle: String? = nil) async throws -> DossierReinscription {
        try decoder(try await envoyer("POST", "/inscriptions/famille/reinscriptions/\(seg(id))/depart", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func piecesReinscription(_ id: String) async throws -> [PieceADeposer] { try await get("/inscriptions/famille/reinscriptions/\(seg(id))/pieces") }

    /// Envoie les pages d'une pièce (photos ou PDF) ; un nouvel envoi remplace le précédent.
    func deposerPieceReinscription(_ id: String, code: String, _ corps: DepotFichiers, cle: String? = nil) async throws -> DepotPieceInscription {
        try decoder(try await envoyer("POST", "/inscriptions/famille/reinscriptions/\(seg(id))/pieces/\(seg(code))/fichiers", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func annulerDepart(_ id: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/inscriptions/famille/reinscriptions/\(seg(id))/depart/annuler", corps: nil, cle: cle)
    }
}
