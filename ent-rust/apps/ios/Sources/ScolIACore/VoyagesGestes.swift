import Foundation

// Voyages (socle 42) : les gestes venus du web. Fil du voyage (`voyages_v0d.rs`), carte d'assistance (`voyages_equipe.rs`),
// espace famille d'une sortie (`voyages_familles.rs`), suivi des signatures et relance (`voyages_v1.rs`). Le serveur décide
// de tout ; rien n'est gardé hors ligne. Tout envoi est confirmé par la personne (écrans `ScolIAUI`).

// MARK: - Fil du voyage

/// `GET /voyages/{id}/journal/publications` : la vue de l'équipe (404 pour qui ne peut pas publier).
public struct FilVoyage: Decodable, Equatable, Sendable {
    public let actif: Bool
    public let fermeLe: String?
    public let publications: [PublicationJournal]
}

public struct ParticipantVoyage: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let eleveId: String
    public let nom: String
    public let prenom: String
    public let classe: String?
    public let etat: String
}

/// Photo prête à partir (déjà réduite et réencodée en JPEG par l'écran).
public struct PhotoBrouillon: Equatable, Sendable {
    public let nom: String
    public let octets: Data
    public init(nom: String, octets: Data) { self.nom = nom; self.octets = octets }
}

public struct PublicationCorps: Encodable, Equatable, Sendable {
    public struct Photo: Encodable, Equatable, Sendable {
        public let nom: String
        public let base64: String
        public let eleves: [String]
    }
    public let type: String
    public let naturePoint: String?
    public let texte: String
    public let aucunEleveIdentifiable: Bool
    public let photos: [Photo]
}

/// La saisie d'une publication. Ce qui est déclaré sur les élèves ne vaut que pour la photo en cours.
public struct BrouillonPublication: Equatable, Sendable {
    /// Vide : un message ; sinon un point de situation (`depart`, `arrivee`, `changement_programme`), sans photo.
    public private(set) var nature = ""
    public var texte = ""
    public private(set) var photo: PhotoBrouillon?
    public var aucunEleveIdentifiable = false
    public var eleves: Set<String> = []

    public static let natures: [(code: String, libelle: String)] = [
        ("", "Message"), ("depart", "Point de situation : départ"), ("arrivee", "Point de situation : arrivée"),
        ("changement_programme", "Changement de programme"),
    ]
    public static let texteMaxMessage = 4000
    public static let texteMaxPoint = 300
    public static let photoMaxOctets = 5 * 1024 * 1024
    public static let photoCoteMax = 2048

    public init() {}

    public var estPoint: Bool { !nature.isEmpty }

    /// Autre photo, autres élèves : la déclaration et les coches repartent de zéro.
    public mutating func changerPhoto(_ p: PhotoBrouillon?) {
        photo = p
        aucunEleveIdentifiable = false
        eleves = []
    }

    public mutating func changerNature(_ n: String) {
        nature = n
        if estPoint { changerPhoto(nil) }
    }

    public mutating func apresPublication() {
        texte = ""
        changerPhoto(nil)
    }

    public var probleme: String? {
        let t = texte.trimmingCharacters(in: .whitespacesAndNewlines)
        if t.isEmpty && photo == nil { return "Écrivez un message ou choisissez une photo." }
        let max = estPoint ? Self.texteMaxPoint : Self.texteMaxMessage
        if t.unicodeScalars.count > max { return "Texte trop long : \(max) caractères au plus." }
        if let p = photo {
            if p.octets.count > Self.photoMaxOctets { return "Photo trop lourde." }
            if !aucunEleveIdentifiable && eleves.isEmpty {
                return "Cochez les élèves visibles sur la photo, ou indiquez qu'aucun n'est identifiable."
            }
        }
        return nil
    }

    public var corps: PublicationCorps? {
        guard probleme == nil else { return nil }
        let marques = aucunEleveIdentifiable ? [] : eleves.sorted()
        return PublicationCorps(
            type: estPoint ? "point_de_situation" : "message", naturePoint: estPoint ? nature : nil,
            texte: texte.trimmingCharacters(in: .whitespacesAndNewlines),
            aucunEleveIdentifiable: photo != nil && aucunEleveIdentifiable,
            photos: photo.map { [PublicationCorps.Photo(nom: $0.nom, base64: $0.octets.base64EncodedString(), eleves: marques)] } ?? [])
    }
}

// MARK: - Carte d'assistance

public struct CarteAssistanceVoyage: Decodable, Equatable, Sendable {
    public let nom: String?
    public let peutDeposer: Bool
}

/// Fichier choisi pour un dépôt (carte d'assistance, document demandé à la famille).
public struct FichierVoyage: Equatable, Sendable {
    public let nom: String
    public let mime: String
    public let octets: Data

    public static let maxOctets = 10 * 1024 * 1024

    /// `nil` si le fichier est vide, trop lourd, ou n'est ni un PDF ni une image JPEG ou PNG (lus sur les premiers octets).
    public init?(nom: String, octets: Data) {
        guard !octets.isEmpty, octets.count <= Self.maxOctets else { return nil }
        let mime: String
        let ext: String
        if octets.starts(with: Array("%PDF".utf8)) { mime = "application/pdf"; ext = "pdf" }
        else if octets.starts(with: [0xFF, 0xD8, 0xFF]) { mime = "image/jpeg"; ext = "jpg" }
        else if octets.starts(with: [0x89, 0x50, 0x4E, 0x47]) { mime = "image/png"; ext = "png" }
        else { return nil }
        let propre = VoyagesGestes.nomSur(nom)
        let connus = mime == "image/jpeg" ? [".jpg", ".jpeg"] : [".\(ext)"]
        self.nom = connus.contains(where: { propre.lowercased().hasSuffix($0) }) ? propre : "\(propre).\(ext)"
        self.mime = mime
        self.octets = octets
    }
}

// MARK: - Espace famille d'une sortie

public struct InfoFamilleVoyage: Decodable, Equatable, Sendable {
    public let programme: String?
    public let valise: String?
    public let argentPrevoir: String?
    public let demanderPanier: Bool
    public let demanderTelephone: Bool
}

public struct PieceDemandeeVoyage: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let libelle: String
    public let consigne: String?
    public let dateLimite: String?
}

public struct DepotVoyage: Decodable, Equatable, Sendable {
    public let id: String
    public let pieceId: String
    /// Absent quand c'est un autre compte qui a déposé : rien à relire.
    public let nom: String?
    public let deposeLe: String
}

public struct EnfantSortie: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { participantId }
    public let participantId: String
    public let prenom: String
    public let peutRepondre: Bool
    public let panier: String?
    public let telephone: String?
    public let depots: [DepotVoyage]
}

public struct EtapePageSortie: Decodable, Equatable, Sendable {
    public let debut: String
    public let lieu: String?
}

/// Réunion d'information des parents (`reunion` de la page famille) ; `deplacee` : la date a changé au moins une fois.
public struct ReunionSortie: Decodable, Equatable, Sendable {
    public let planifieeLe: String
    public let lieu: String
    public let deplacee: Bool
}

/// `GET /voyages-familles/{id}`.
public struct PageSortieFamille: Decodable, Equatable, Sendable {
    public let sortieId: String
    public let titre: String
    public let debut: String
    public let fin: String
    public let lieu: String?
    public let pointRendezVous: String?
    public let consignesTransport: String?
    public let prixCentimes: Int64?
    public let paiementModalites: String?
    public let etapes: [EtapePageSortie]
    public let info: InfoFamilleVoyage
    public let pieces: [PieceDemandeeVoyage]
    public let enfants: [EnfantSortie]
    public let reponsesOuvertes: Bool
    public let reunion: ReunionSortie?
}

// MARK: - Suivi des signatures

public struct CelluleSuivi: Decodable, Equatable, Sendable {
    public let code: String
    public let etat: String
}

public struct LigneSuivi: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { participantId }
    public let participantId: String
    public let nom: String
    public let prenom: String
    public let classe: String?
    public let etat: String
    public let cellules: [CelluleSuivi]
    public let manque: Bool
}

public struct CampagneSuivi: Decodable, Equatable, Sendable {
    public let statut: String
}

/// `GET /voyages/{id}/exigences` : des états seulement, jamais de motif.
public struct SuiviSignatures: Decodable, Equatable, Sendable {
    public let campagne: CampagneSuivi?
    public let lignes: [LigneSuivi]
}

public struct ApercuRelanceVoyage: Decodable, Equatable, Sendable {
    public let destinatairesComptes: Int
    public let destinatairesSansCompte: Int
    public let participantsConcernes: Int
}

// MARK: - Appels

public extension ApiClient {
    func filVoyage(_ id: String) async throws -> FilVoyage { try await get("/voyages/\(seg(id))/journal/publications") }

    func ouvrirFilVoyage(_ id: String, cle: String? = nil) async throws -> FilVoyage {
        try decoder(try await envoyer("POST", "/voyages/\(seg(id))/journal/activer", corps: Data("{}".utf8), cle: cle))
    }

    func fermerFilVoyage(_ id: String, cle: String? = nil) async throws -> FilVoyage {
        try decoder(try await envoyer("POST", "/voyages/\(seg(id))/journal/fermer", corps: Data("{}".utf8), cle: cle))
    }

    func publierFilVoyage(_ id: String, _ corps: PublicationCorps, cle: String? = nil) async throws -> PublicationJournal {
        try decoder(try await envoyer("POST", "/voyages/\(seg(id))/journal/publications", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    /// Prévient les familles des participants qu'une publication est à lire (une fois par famille).
    func prevenirPublicationVoyage(_ id: String, publication: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/voyages/\(seg(id))/journal/publications/\(seg(publication))/prevenir", corps: Data("{}".utf8), cle: cle)
    }
    func retirerPublicationVoyage(_ id: String, publication: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/voyages/\(seg(id))/journal/publications/\(seg(publication))/retirer", corps: Data("{}".utf8), cle: cle)
    }

    func photoFilVoyage(_ id: String, photo: String) async throws -> Data {
        try await getBrut("/voyages/\(seg(id))/journal/photos/\(seg(photo))")
    }

    func participantsVoyage(_ id: String) async throws -> [ParticipantVoyage] { try await get("/voyages/\(seg(id))/participants") }

    func carteAssistanceVoyage(_ id: String) async throws -> CarteAssistanceVoyage { try await get("/voyages/\(seg(id))/carte-assistance") }

    func contenuCarteAssistanceVoyage(_ id: String) async throws -> Data { try await getBrut("/voyages/\(seg(id))/carte-assistance/fichier") }

    func deposerCarteAssistanceVoyage(_ id: String, _ f: FichierVoyage, cle: String? = nil) async throws -> CarteAssistanceVoyage {
        let corps = try Self.encodeur.encode(["nom": f.nom, "mime_type": f.mime, "contenu_base64": f.octets.base64EncodedString()])
        return try decoder(try await envoyer("PUT", "/voyages/\(seg(id))/carte-assistance", corps: corps, cle: cle))
    }

    func pageSortieFamille(_ id: String) async throws -> PageSortieFamille { try await get("/voyages-familles/\(seg(id))") }

    /// `panier` : `etablissement` ou `famille`.
    func choisirPanierSortie(_ id: String, participant: String, panier: String, cle: String? = nil) async throws {
        _ = try await envoyer("PUT", "/voyages-familles/\(seg(id))/enfants/\(seg(participant))/reponse",
                              corps: try Self.encodeur.encode(["panier": panier]), cle: cle)
    }

    /// Un numéro vide efface celui qui était donné.
    func donnerTelephoneSortie(_ id: String, participant: String, telephone: String, cle: String? = nil) async throws {
        _ = try await envoyer("PUT", "/voyages-familles/\(seg(id))/enfants/\(seg(participant))/reponse",
                              corps: try Self.encodeur.encode(["telephone": telephone.trimmingCharacters(in: .whitespaces)]), cle: cle)
    }

    func deposerPieceSortie(_ id: String, participant: String, piece: String, _ f: FichierVoyage, cle: String? = nil) async throws {
        let corps = try Self.encodeur.encode(["nom": f.nom, "contenu_base64": f.octets.base64EncodedString()])
        _ = try await envoyer("PUT", "/voyages-familles/\(seg(id))/enfants/\(seg(participant))/pieces/\(seg(piece))", corps: corps, cle: cle)
    }

    func relirePieceSortie(_ id: String, participant: String, piece: String) async throws -> Data {
        try await getBrut("/voyages-familles/\(seg(id))/enfants/\(seg(participant))/pieces/\(seg(piece))")
    }

    /// L'autorisation de sortie du territoire préparée (PDF), en mémoire ; le serveur juge le droit (autorité parentale, mineur).
    func astEnfantSortie(_ id: String, participant: String) async throws -> Data {
        try await getBrut("/voyages/famille/\(seg(id))/participants/\(seg(participant))/ast")
    }

    /// « Pièce d'identité vue » : seul le type est envoyé, aucune photo, aucune copie.
    func noterPieceVue(_ id: String, participant: String, type: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/voyages/\(seg(id))/participants/\(seg(participant))/pieces-vues",
                              corps: try Self.encodeur.encode(["type_piece": type]), cle: cle)
    }

    func suiviSignaturesVoyage(_ id: String) async throws -> SuiviSignatures { try await get("/voyages/\(seg(id))/exigences") }

    func apercuRelanceVoyage(_ id: String) async throws -> ApercuRelanceVoyage { try await get("/voyages/\(seg(id))/relance/apercu") }

    /// Après l'aperçu lu et confirmé.
    func relancerSignaturesVoyage(_ id: String, cle: String? = nil) async throws -> ApercuRelanceVoyage {
        let corps = try JSONSerialization.data(withJSONObject: ["confirme": true])
        return try decoder(try await envoyer("POST", "/voyages/\(seg(id))/relance", corps: corps, cle: cle))
    }
}

// MARK: - Logique d'écran

public enum VoyagesGestes {
    public static func intitule(_ p: PublicationJournal) -> String {
        guard p.type == "point_de_situation" else { return "Message" }
        switch p.naturePoint {
        case "depart": return "Départ"
        case "arrivee": return "Arrivée"
        case "changement_programme": return "Changement de programme"
        default: return "Message"
        }
    }

    private static func sansFraction(_ iso: String) -> String {
        iso.replacingOccurrences(of: #"\.\d+"#, with: "", options: .regularExpression)
    }

    /// Heure de Paris (le serveur date en UTC, parfois à la microseconde).
    public static func dateHeure(_ iso: String) -> String { Sorties.dateHeure(sansFraction(iso)) }

    public static func periode(_ debut: String, _ fin: String) -> String { Sorties.periode(sansFraction(debut), sansFraction(fin)) }

    /// Heure de Paris.
    public static func titrePublication(_ p: PublicationJournal) -> String {
        "\(intitule(p)) · \(dateHeure(p.publieeLe))" + (p.retiree == true ? " · retirée" : "")
    }

    public static func libelleMasquees(_ p: PublicationJournal) -> String? {
        guard let n = p.photosMasquees, n > 0 else { return nil }
        return "\(n) photo\(n > 1 ? "s non montrées" : " non montrée") aux familles, faute de consentement."
    }

    /// Les élèves que le serveur accepte sur une photo.
    public static func marquables(_ l: [ParticipantVoyage]) -> [ParticipantVoyage] {
        l.filter { !["propose", "liste_attente", "desiste", "retire"].contains($0.etat) }
    }

    /// Nom de fichier sans chemin ni caractère de contrôle.
    public static func nomSur(_ nom: String) -> String {
        var interdits = CharacterSet.controlCharacters
        interdits.insert(charactersIn: "/\\")
        let n = nom.components(separatedBy: interdits).joined().trimmingCharacters(in: .whitespaces)
        let court = String(n.suffix(120))
        return court.isEmpty || court == "." || court == ".." ? "fichier" : court
    }

    /// « Réunion d'information des parents : 14/01/2027 à 18:30 · Salle 3 (date modifiée) » ; `nil` sans réunion.
    public static func libelleReunion(_ r: ReunionSortie?) -> String? {
        guard let r else { return nil }
        return "Réunion d'information des parents : \(dateHeure(r.planifieeLe))" + (r.lieu.isEmpty ? "" : " · \(r.lieu)")
            + (r.deplacee ? " (date modifiée)" : "")
    }

    public static let piecesIdentite: [(code: String, libelle: String)] = [
        ("cni", "Carte nationale d'identité"), ("passeport", "Passeport"), ("titre_sejour", "Titre de séjour"),
    ]

    /// Bloqué : le serveur n'en donne pas la cause et le mobile n'en cherche pas.
    public static func estBloque(_ p: ParticipantVoyage) -> Bool { p.etat == "bloque" }

    public static func detailParticipant(_ p: ParticipantVoyage) -> String {
        var morceaux: [String] = []
        if let c = p.classe, !c.isEmpty { morceaux.append(c) }
        if estBloque(p) {
            morceaux.append("Bloqué")
        } else if !p.etat.isEmpty {
            morceaux.append(Sorties.libelleParticipant(p.etat))
        }
        return morceaux.joined(separator: " · ")
    }

    public static func questionPieceVue(_ p: ParticipantVoyage, _ code: String) -> String {
        let libelle = piecesIdentite.first { $0.code == code }?.libelle ?? code
        return "Confirmer que vous avez vu la pièce d'identité de \(p.prenom) \(p.nom) (\(libelle)) ? "
            + "Seule la mention « vue » est notée : aucune photo n'est prise, aucune copie n'est conservée."
    }

    public static func libellePanier(_ choix: String?) -> String {
        switch choix {
        case "etablissement": return "Choix actuel : panier préparé par l'établissement."
        case "famille": return "Choix actuel : repas préparé à la maison."
        default: return "Aucun choix pour le moment."
        }
    }

    /// Même règle que le serveur ; vide : le numéro est effacé.
    public static func telephoneRecevable(_ t: String) -> Bool {
        let s = t.trimmingCharacters(in: .whitespaces)
        if s.isEmpty { return true }
        let chiffres = "0123456789"
        return (6...25).contains(s.unicodeScalars.count) && s.allSatisfy { chiffres.contains($0) || " +.-()".contains($0) }
            && s.filter { chiffres.contains($0) }.count >= 6
    }

    public static let filtresSuivi: [(code: String, libelle: String)] = [
        ("tous", "Tous les élèves"), ("incomplets", "Dossier incomplet"), ("refus", "Refus"), ("bloques", "Bloqués"),
        ("revoir", "Signature à revoir"), ("prets", "Prêts"),
    ]

    public static func garder(_ l: LigneSuivi, _ filtre: String) -> Bool {
        switch filtre {
        case "incomplets": return l.manque
        case "refus": return l.cellules.contains { $0.etat == "refusee" }
        case "bloques": return l.etat == "bloque"
        case "revoir": return l.cellules.contains { $0.etat == "a_revoir" }
        case "prets": return l.etat == "pret"
        default: return true
        }
    }

    public static func libelleExigence(_ code: String) -> String {
        switch code {
        case "autorisation_participation": return "Autorisation"
        case "autorisation_soins": return "Soins"
        case "droit_image": return "Image"
        case "desaccord_titulaire": return "Désaccord"
        default: return "Pièce"
        }
    }

    public static func libelleEtatExigence(_ etat: String) -> String {
        switch etat {
        case "attendue": return "attendue"
        case "remplie": return "reçue"
        case "refusee": return "refusée"
        case "a_revoir": return "à revoir"
        case "derogee": return "dispensée"
        case "levee": return "levé"
        default: return "à suivre"
        }
    }

    public static func detailSuivi(_ l: LigneSuivi) -> String {
        let cellules = l.cellules.map { "\(libelleExigence($0.code)) \(libelleEtatExigence($0.etat))" }.joined(separator: ", ")
        return cellules + (l.etat == "bloque" ? " · bloqué" : "")
    }

    public static func bilanSuivi(_ lignes: [LigneSuivi]) -> String {
        "\(lignes.count) élève(s), \(lignes.filter { $0.manque }.count) dossier(s) incomplet(s), \(lignes.filter { garder($0, "refus") }.count) refus."
    }

    public static func texteApercu(_ a: ApercuRelanceVoyage) -> String {
        "\(a.participantsConcernes) élève(s) sans autorisation : \(a.destinatairesComptes) compte(s) recevront la relance."
    }
}

public extension PublicationCorps {
    /// Une même publication renvoyée après une coupure garde la même clé d'idempotence.
    var hashableIntention: String {
        let photo = photos.map { "\($0.base64.hashValue):\($0.eleves.joined(separator: ","))" }.joined(separator: ";")
        return "\(type):\(naturePoint ?? ""):\(texte):\(aucunEleveIdentifiable):\(photo)"
    }
}
