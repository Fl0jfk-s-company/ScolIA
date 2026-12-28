import Foundation

// Documents : classer des scans dans les dossiers d'élèves (socle 7, lot L5 D11). Miroir de `ClassementScans.kt`.
// Sources : écran web `classement_scans` (branche `claude/project-thread-9c11aq`, commit 4a9da7fd42, pas encore dans ENT) ; route déjà
// dans ENT : `POST /eleves/{id}/documents` (`DeposerDocumentBody`, `DocumentMetaDto`). Droit `documents.deposer` jugé par le serveur
// élève par élève (portée, type réel, antivirus, taille). Le mobile ne fait que ranger : aucune lecture de pièce, aucune conservation,
// aucune élimination. L'élève est proposé d'après le nom du fichier, sur l'appareil ; la personne vérifie et confirme avant tout envoi.

public extension Module {
    static let classementScans = Module(id: "classementScans", titre: "Classer des scans", ordre: 218, symbole: "tray.and.arrow.down")
}

/// `POST /eleves/{id}/documents` : même corps que l'écran web (confidentialité « standard »).
public struct DeposerPieceBody: Encodable, Equatable, Sendable {
    public let titre: String
    public let tiroir: String
    public let confidentialite: String
    public let mimeType: String
    public let contenuBase64: String
    public init(titre: String, tiroir: String, confidentialite: String, mimeType: String, contenuBase64: String) {
        self.titre = titre; self.tiroir = tiroir; self.confidentialite = confidentialite; self.mimeType = mimeType; self.contenuBase64 = contenuBase64
    }
}

/// Réponse du serveur (`DocumentMetaDto`) : métadonnées seulement, jamais le contenu.
public struct PieceRangee: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let eleveId: String
    public let titre: String
    public let tiroir: String
    public let confidentialite: String
}

public extension ApiClient {
    func rangerScan(_ eleveId: String, _ corps: DeposerPieceBody, cle: String? = nil) async throws -> PieceRangee {
        try decoder(try await envoyer("POST", "/eleves/\(seg(eleveId))/documents", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    /// Élèves candidats pour un fichier : une recherche par mot du nom de fichier (ma portée, le serveur juge), réunies sans doublon.
    /// Une recherche refusée ou vide ne fait que retirer des candidats.
    func candidatsScan(_ fichier: String) async throws -> [EleveLigne] {
        var vus: [String: EleveLigne] = [:]
        var ordre: [String] = []
        for t in ClassementScans.termesDeRecherche(fichier) {
            let l: [EleveLigne]
            do { l = try await listerEleves(t, decalage: 0, limite: 50).eleves } catch ErreurApi.interdit { l = [] } catch ErreurApi.introuvable { l = [] }
            for e in l where vus[e.id] == nil { vus[e.id] = e; ordre.append(e.id) }
        }
        return ordre.compactMap { vus[$0] }
    }
}

public enum ClassementScans {
    public static let actionDeposer = "documents.deposer"

    /// Comme le web : le droit de déposer dans les dossiers ; le serveur juge élève par élève.
    public static let declaration = DeclarationModule(.classementScans) { c in
        c.profil == .personnel && c.a(ClassementScans.actionDeposer)
    }

    /// Fichiers en attente à la fois, ceux déjà rangés ne comptent plus (le web en accepte 40 ; sur téléphone, une pile plus courte).
    public static let fichiersMax = 20
    /// Plafond serveur 10 Mio ; marge pour l'encodage base64 du corps. Au-delà, le dépôt se fait sur le web.
    public static let octetsMax = 7 * 1024 * 1024
    public static let titreMax = 200
    public static let confidentialite = "standard"
    public static let titreDefaut = "Pièce numérisée"
    public static let typesAcceptes = ["application/pdf", "image/jpeg", "image/png"]
    public static let rapportDepose = "Rangé"
    public static let coupure = "La connexion a échoué : le dépôt n'est peut-être pas parti. Rouvrez le dossier de l'élève pour le vérifier avant de recommencer."

    /// Tiroirs acceptés par le serveur, dans l'ordre d'affichage (le serveur accepte aussi `sante`, non proposé ici).
    public static let tiroirs: [(code: String, libelle: String)] = [
        ("administratif", "Administratif"), ("scolaire", "Scolaire"), ("famille", "Famille"), ("autre", "Autre"),
    ]

    /// Mots en minuscules sans accents ; tout ce qui n'est pas une lettre sépare (même règle que le web).
    public static func mots(_ s: String) -> [String] {
        let sansAccent: [Character: Character] = [
            "à": "a", "â": "a", "ä": "a", "á": "a", "é": "e", "è": "e", "ê": "e", "ë": "e", "î": "i", "ï": "i", "í": "i",
            "ô": "o", "ö": "o", "ó": "o", "ù": "u", "û": "u", "ü": "u", "ú": "u", "ç": "c", "ÿ": "y", "ñ": "n",
        ]
        var sortie = ""
        for ch in s.lowercased() {
            if let c = sansAccent[ch] { sortie.append(c) } else if ch.isLetter { sortie.append(ch) } else { sortie.append(" ") }
        }
        return sortie.split(separator: " ").map(String.init)
    }

    private static func sansExtension(_ fichier: String) -> String {
        guard let i = fichier.lastIndex(of: ".") else { return fichier }
        return String(fichier[fichier.startIndex..<i])
    }

    /// Le seul élève dont tous les mots du nom et du prénom sont dans le nom du fichier ; deux candidats ou aucun : `nil`.
    public static func proposer(_ fichier: String, parmi eleves: [EleveLigne]) -> EleveLigne? {
        let f = mots(sansExtension(fichier))
        let trouves = eleves.filter { e in
            let n = mots(e.nom), p = mots(e.prenom)
            return !n.isEmpty && !p.isEmpty && (n + p).allSatisfy { f.contains($0) }
        }
        return trouves.count == 1 ? trouves[0] : nil
    }

    /// Mots du nom de fichier à chercher auprès du serveur (les plus longs d'abord, trois au plus) pour réunir les candidats.
    public static func termesDeRecherche(_ fichier: String) -> [String] {
        var vus = Set<String>()
        let m = mots(sansExtension(fichier)).filter { $0.count >= 2 && vus.insert($0).inserted }
        return Array(m.sorted { $0.count > $1.count }.prefix(3))
    }

    /// Type du fichier d'après son extension, à défaut de type fourni par l'appareil ; `nil` : non accepté.
    public static func typeMime(_ fichier: String, fourni: String? = nil) -> String? {
        if let fourni, typesAcceptes.contains(fourni) { return fourni }
        guard let i = fichier.lastIndex(of: ".") else { return nil }
        switch fichier[fichier.index(after: i)...].lowercased() {
        case "pdf": return "application/pdf"
        case "jpg", "jpeg": return "image/jpeg"
        case "png": return "image/png"
        default: return nil
        }
    }

    /// Première chose à corriger sur un fichier (`nil` : prêt à ranger).
    public static func erreurFichier(type: String?, octets: Int) -> String? {
        if type == nil || !typesAcceptes.contains(type!) { return "Fichier non accepté (PDF, JPEG ou PNG)." }
        if octets <= 0 { return "Fichier vide." }
        if octets > octetsMax { return "Fichier trop lourd pour le téléphone : déposez-le depuis le web." }
        return nil
    }

    /// « Pièce numérisée : assurance.pdf », borné à la longueur acceptée par le serveur.
    public static func titre(intitule: String, fichier: String) -> String {
        let t = intitule.trimmingCharacters(in: .whitespacesAndNewlines)
        return String("\(t.isEmpty ? titreDefaut : t) : \(fichier)".prefix(titreMax))
    }

    public static func corps(intitule: String, fichier: String, tiroir: String, type: String, octets: Data) -> DeposerPieceBody {
        DeposerPieceBody(titre: titre(intitule: intitule, fichier: fichier), tiroir: tiroir, confidentialite: confidentialite, mimeType: type, contenuBase64: octets.base64EncodedString())
    }

    /// Sans l'élève choisi et confirmé, rien ne part.
    public static func etat(eleve: EleveLigne?, propose: Bool, erreur: String?) -> String {
        if let erreur { return erreur }
        if eleve == nil { return "Élève à choisir" }
        return propose ? "Proposé, à vérifier" : "Prêt à ranger"
    }

    public static func nomComplet(_ e: EleveLigne) -> String { "\(e.prenom) \(e.nom)" }

    public static func phraseConfirmation(_ n: Int) -> String {
        n == 1 ? "Ranger ce scan dans le dossier de l'élève choisi ?" : "Ranger ces \(n) scans dans les dossiers des élèves choisis ?"
    }

    public static func phraseBilan(rangees: Int, refusees: Int) -> String {
        let a = rangees == 0 ? "Aucun scan rangé" : rangees == 1 ? "1 scan rangé" : "\(rangees) scans rangés"
        return refusees == 0 ? "\(a)." : "\(a), \(refusees) refusé(s) : la raison est indiquée sur chaque ligne."
    }

    /// Clé d'intention : même fichier, même élève, même contenu, même tiroir = une seule pièce, même si l'envoi est rejoué.
    public static func intention(eleveId: String, fichier: String, empreinte: Int, tiroir: String) -> String {
        "scan-classer:\(eleveId):\(fichier):\(empreinte):\(tiroir)"
    }
}
