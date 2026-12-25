import Foundation

/// Rendre un travail en ligne (cahier de textes, socle 20, lot C5), miroir de `RemiseCopie.kt` : l'élève voit ses
/// travaux « à rendre en ligne », rédige sa réponse (brouillon, puis dépôt **après confirmation** : un dépôt est horodaté,
/// numéroté et ne se retire pas), lit l'accusé de réception et le retour du professeur, et peut demander un délai. Le
/// serveur décide de tout (clôture, retard accepté, groupes, droits) ; **fichiers et photos de copie, travail en groupe et
/// « je n'arrive pas à déposer » restent sur le web** (D-003), et la famille ne lit jamais les dépôts (R-C37) : écran réservé
/// à l'élève. Aucune donnée gardée hors ligne.
public extension Module {
    static let remiseCopie = Module(id: "remiseCopie", titre: "Mes rendus", ordre: 162, symbole: "square.and.pencil")
}

public enum RemiseCopie {
    public static let declaration = DeclarationModule(.remiseCopie) { c in c.profil == .eleve }

    public static let texteMax = 20_000
    public static let commentaireMax = 2_000
    public static let messageDelaiMax = 1_000
    public static let joursAvant = 14
    public static let joursApres = 28

    public static let messageCoupure = "Le dépôt n'est peut-être pas parti. Rouvrez le travail pour vérifier, ou réessayez : il ne sera pas déposé deux fois."

    /// Période de l'agenda : deux semaines passées (retards, retours) et quatre semaines à venir (`aaaa-mm-jj`).
    public static func periode(_ aujourdhui: Date, calendrier: Calendar = Calendar(identifier: .gregorian)) -> (du: String, au: String) {
        func iso(_ d: Date) -> String {
            let c = calendrier.dateComponents([.year, .month, .day], from: d)
            return String(format: "%04d-%02d-%02d", c.year ?? 0, c.month ?? 0, c.day ?? 0)
        }
        let du = calendrier.date(byAdding: .day, value: -joursAvant, to: aujourdhui) ?? aujourdhui
        let au = calendrier.date(byAdding: .day, value: joursApres, to: aujourdhui) ?? aujourdhui
        return (iso(du), iso(au))
    }

    /// Travaux à rendre en ligne, dans l'ordre des échéances ; les évaluations, sorties et travaux sans rendu sont écartés.
    public static func aRendre(_ a: AgendaRemises) -> [LigneAgendaRemise] {
        a.lignes.filter { $0.genre == "travail" && $0.rendu == "en_ligne" }.sorted {
            ($0.jour, $0.heure ?? "", $0.titre) < ($1.jour, $1.heure ?? "", $1.titre)
        }
    }

    public static func libelleStatut(_ statut: String?) -> String {
        switch statut {
        case nil, "a_faire"?: return "À rendre"
        case "rendu"?: return "Rendu"
        case "en_retard"?: return "En retard"
        case "non_rendu"?: return "Non rendu"
        case "dispense"?: return "Dispensé"
        case "excuse"?: return "Excusé"
        case "retour_disponible"?: return "Retour disponible"
        default: return "En cours"
        }
    }

    public static func libelleEtat(_ etat: String) -> String {
        switch etat {
        case "aucune": return "Rien de déposé"
        case "brouillon": return "Brouillon enregistré, pas encore déposé"
        case "deposee": return "Déposé"
        case "a_refaire": return "À refaire"
        default: return etat
        }
    }

    public static func jour(_ iso: String) -> String {
        let p = iso.prefix(10).split(separator: "-")
        return p.count == 3 ? "\(p[2])/\(p[1])/\(p[0])" : iso
    }

    /// `18:00:00` devient `18h00` ; illisible : rendu tel quel.
    public static func heure(_ h: String) -> String {
        let p = h.split(separator: ":")
        return p.count >= 2 && p[0].count == 2 && p[1].count == 2 ? "\(p[0])h\(p[1])" : h
    }

    /// `Potions · À rendre · pour le 21/12/2026 à 18h00` (la prolongation individuelle est dite sans motif).
    public static func detail(_ l: LigneAgendaRemise) -> String {
        var p: [String] = []
        if !l.matiere.isEmpty { p.append(l.matiere) }
        p.append(libelleStatut(l.statut))
        p.append("pour le \(jour(l.jour))" + (l.heure.map { " à \(heure($0))" } ?? ""))
        if l.echeanceProlongee { p.append("délai accordé") }
        return p.joined(separator: " · ")
    }

    public static func echeance(_ r: RemiseLue) -> String {
        "À rendre avant le \(jour(r.echeanceJour)) à \(heure(r.echeanceHeure))" + (r.delaiAccorde ? " (délai accordé)" : "")
    }

    /// Dépôt : texte obligatoire côté appli (les fichiers se déposent sur le web).
    public static func erreurTexte(_ saisie: String) -> String? {
        let t = saisie.trimmingCharacters(in: .whitespacesAndNewlines)
        if t.isEmpty { return "Écrivez votre réponse avant de la déposer." }
        if t.count > texteMax { return "\(texteMax) caractères au plus." }
        return nil
    }

    public static func erreurCommentaire(_ saisie: String) -> String? {
        saisie.trimmingCharacters(in: .whitespacesAndNewlines).count > commentaireMax ? "\(commentaireMax) caractères au plus." : nil
    }

    public static func erreurDelai(_ saisie: String) -> String? {
        saisie.trimmingCharacters(in: .whitespacesAndNewlines).count > messageDelaiMax ? "\(messageDelaiMax) caractères au plus." : nil
    }

    /// Corps d'un brouillon ou d'un dépôt ; `nil` si la saisie est invalide. Un commentaire vide n'est pas envoyé.
    public static func corps(texte: String, commentaire: String, pourDepot: Bool) -> CorpsCopie? {
        let t = texte.trimmingCharacters(in: .whitespacesAndNewlines)
        let c = commentaire.trimmingCharacters(in: .whitespacesAndNewlines)
        if erreurCommentaire(commentaire) != nil { return nil }
        if pourDepot && erreurTexte(texte) != nil { return nil }
        if t.count > texteMax { return nil }
        return CorpsCopie(texte: t.isEmpty ? nil : t, commentaire: c.isEmpty ? nil : c)
    }

    /// Texte repris dans le champ : le brouillon enregistré, sinon le dernier dépôt (à refaire).
    public static func texteInitial(_ r: RemiseLue) -> String {
        r.brouillon?.texte ?? r.depots.first(where: \.courant)?.texte ?? ""
    }

    public static func commentaireInitial(_ r: RemiseLue) -> String { r.brouillon?.commentaire ?? "" }

    public static func confirmationDepot(_ r: RemiseLue) -> String {
        "Déposer votre réponse pour « \(r.titre) » ? Elle sera horodatée et vous recevrez un accusé de réception."
            + (r.nbDepots > 0 ? " Ce dépôt remplacera le précédent (le professeur voit le dernier)." + avertissementFichiers(r) : "")
    }

    private static func avertissementFichiers(_ r: RemiseLue) -> String {
        let n = r.depots.first { $0.courant }?.nbFichiers ?? 0
        return n > 0 ? " Le dépôt actuel comporte \(n) fichier(s) déposé(s) sur le site : ils ne seront pas repris, seul votre texte sera envoyé." : ""
    }

    /// Un brouillon n'a de sens qu'avant le dépôt, ou quand le professeur demande de refaire le travail.
    public static func brouillonPossible(_ r: RemiseLue) -> Bool { ["aucune", "brouillon", "a_refaire"].contains(r.etat) }

    /// Famille de clés d'idempotence : une nouvelle action sur ce travail remplace les clés des précédentes.
    public static func famille(_ travailId: String) -> String { "copie:\(travailId):" }

    /// Accusé de réception en clair : `Dépôt n° 1 reçu le 21/12/2026 à 17h42` (+ « en retard »).
    public static func accuse(_ a: AccuseCopie) -> String {
        "Dépôt n° \(a.numero) reçu le \(jour(a.recuJour)) à \(heure(a.recuHeure))" + (a.enRetard ? " (en retard)" : "")
    }

    /// Note du retour : la valeur seulement si le professeur l'a choisie ; un statut n'est jamais converti en « 0 / 20 ».
    public static func note(_ r: RetourCopie) -> String? {
        if let s = r.noteStatut {
            switch s {
            case "absent": return "Absent"
            case "dispense": return "Dispensé"
            case "a_rattraper": return "À rattraper"
            case "non_note": return "Non noté"
            case "non_rendu": return "Non rendu"
            case "annule": return "Annulé"
            default: return nil
            }
        }
        guard let v = r.noteValeur else { return nil }
        return nombre(v) + (r.noteSur.map { " / \(nombre($0))" } ?? "")
    }

    private static func nombre(_ v: Double) -> String {
        if v.truncatingRemainder(dividingBy: 1) == 0 { return String(Int(v)) }
        var t = String(format: "%.2f", v).replacingOccurrences(of: ".", with: ",")
        while t.hasSuffix("0") { t.removeLast() }
        if t.hasSuffix(",") { t.removeLast() }
        return t
    }

    public static func libelleNiveau(_ n: String?) -> String {
        switch n {
        case "non_atteint"?: return "Non atteint"
        case "partiel"?: return "Partiellement atteint"
        case "atteint"?: return "Atteint"
        case "depasse"?: return "Dépassé"
        default: return "Non évalué"
        }
    }

    public static func libelleDelai(_ d: DelaiCopie) -> String {
        switch d.etat {
        case "ouverte": return "Demande de délai envoyée, en attente de réponse."
        case "acceptee": return "Délai accordé."
        case "refusee": return "Demande de délai refusée."
        default: return "Demande de délai : \(d.etat)."
        }
    }

    public static func intentionDepot(_ id: String, _ c: CorpsCopie) -> String { "copie-depot:\(id):\(c.texte ?? "")|\(c.commentaire ?? "")" }
    public static func intentionBrouillon(_ id: String, _ c: CorpsCopie) -> String { "copie-brouillon:\(id):\(c.texte ?? "")|\(c.commentaire ?? "")" }
    public static func intentionDelai(_ id: String, _ message: String) -> String {
        "copie-delai:\(id):\(message.trimmingCharacters(in: .whitespacesAndNewlines))"
    }
}

// MARK: - Rendre un travail (cahier de textes, socle 20, lot C5)
// Sources : `ent-types/src/cahier_c3.rs` (agenda) et `cahier_c5.rs` (`RemiseLueDto`, `AccuseDto`, `DepotBody`, `DemandeDelaiBody`).

public struct LigneAgendaRemise: Codable, Identifiable, Equatable, Sendable {
    public let genre: String
    public let id: String
    public let matiere: String
    public let titre: String
    public let jour: String
    public let heure: String?
    /// `aucun`, `en_ligne` ou `en_classe`.
    public let rendu: String?
    public let statut: String?
    public let echeanceProlongee: Bool

    public init(genre: String = "travail", id: String, matiere: String = "", titre: String = "", jour: String, heure: String? = nil,
                rendu: String? = nil, statut: String? = nil, echeanceProlongee: Bool = false) {
        self.genre = genre; self.id = id; self.matiere = matiere; self.titre = titre; self.jour = jour; self.heure = heure
        self.rendu = rendu; self.statut = statut; self.echeanceProlongee = echeanceProlongee
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        genre = try c.decodeIfPresent(String.self, forKey: .genre) ?? ""
        id = try c.decode(String.self, forKey: .id)
        matiere = try c.decodeIfPresent(String.self, forKey: .matiere) ?? ""
        titre = try c.decodeIfPresent(String.self, forKey: .titre) ?? ""
        jour = try c.decode(String.self, forKey: .jour)
        heure = try c.decodeIfPresent(String.self, forKey: .heure)
        rendu = try c.decodeIfPresent(String.self, forKey: .rendu)
        statut = try c.decodeIfPresent(String.self, forKey: .statut)
        echeanceProlongee = try c.decodeIfPresent(Bool.self, forKey: .echeanceProlongee) ?? false
    }
}

/// `GET /cahier/c3/agenda` : seules les lignes sont lues ici.
public struct AgendaRemises: Codable, Equatable, Sendable {
    public let lignes: [LigneAgendaRemise]
    public init(lignes: [LigneAgendaRemise] = []) { self.lignes = lignes }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        lignes = try c.decodeIfPresent([LigneAgendaRemise].self, forKey: .lignes) ?? []
    }
}

public struct AccuseCopie: Codable, Equatable, Sendable {
    public let numero: Int
    public let recuJour: String
    public let recuHeure: String
    public let auNomDe: Bool
    public let deposePar: String?
    public let nbFichiers: Int
    public let texte: String?
    public let courant: Bool
    public let enRetard: Bool

    public init(numero: Int = 0, recuJour: String = "", recuHeure: String = "", auNomDe: Bool = false, deposePar: String? = nil,
                nbFichiers: Int = 0, texte: String? = nil, courant: Bool = false, enRetard: Bool = false) {
        self.numero = numero; self.recuJour = recuJour; self.recuHeure = recuHeure; self.auNomDe = auNomDe; self.deposePar = deposePar
        self.nbFichiers = nbFichiers; self.texte = texte; self.courant = courant; self.enRetard = enRetard
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        numero = try c.decodeIfPresent(Int.self, forKey: .numero) ?? 0
        recuJour = try c.decodeIfPresent(String.self, forKey: .recuJour) ?? ""
        recuHeure = try c.decodeIfPresent(String.self, forKey: .recuHeure) ?? ""
        auNomDe = try c.decodeIfPresent(Bool.self, forKey: .auNomDe) ?? false
        deposePar = try c.decodeIfPresent(String.self, forKey: .deposePar)
        nbFichiers = try c.decodeIfPresent(Int.self, forKey: .nbFichiers) ?? 0
        texte = try c.decodeIfPresent(String.self, forKey: .texte)
        courant = try c.decodeIfPresent(Bool.self, forKey: .courant) ?? false
        enRetard = try c.decodeIfPresent(Bool.self, forKey: .enRetard) ?? false
    }
}

public struct BrouillonCopie: Codable, Equatable, Sendable {
    public let texte: String?
    public let commentaire: String?
    public init(texte: String? = nil, commentaire: String? = nil) { self.texte = texte; self.commentaire = commentaire }
}

public struct CritereCopie: Codable, Equatable, Sendable {
    public let libelle: String
    public let niveau: String?
    public init(libelle: String = "", niveau: String? = nil) { self.libelle = libelle; self.niveau = niveau }
}

public struct RetourCopie: Codable, Equatable, Sendable {
    public let modifie: Bool
    public let commentaire: String
    public let criteres: [CritereCopie]
    public let noteValeur: Double?
    public let noteSur: Double?
    public let noteStatut: String?

    public init(modifie: Bool = false, commentaire: String = "", criteres: [CritereCopie] = [], noteValeur: Double? = nil, noteSur: Double? = nil, noteStatut: String? = nil) {
        self.modifie = modifie; self.commentaire = commentaire; self.criteres = criteres
        self.noteValeur = noteValeur; self.noteSur = noteSur; self.noteStatut = noteStatut
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        modifie = try c.decodeIfPresent(Bool.self, forKey: .modifie) ?? false
        commentaire = try c.decodeIfPresent(String.self, forKey: .commentaire) ?? ""
        criteres = try c.decodeIfPresent([CritereCopie].self, forKey: .criteres) ?? []
        noteValeur = try c.decodeIfPresent(Double.self, forKey: .noteValeur)
        noteSur = try c.decodeIfPresent(Double.self, forKey: .noteSur)
        noteStatut = try c.decodeIfPresent(String.self, forKey: .noteStatut)
    }
}

public struct DelaiCopie: Codable, Equatable, Sendable {
    public let etat: String
    public let message: String?
    public let reponse: String?
    public init(etat: String = "", message: String? = nil, reponse: String? = nil) { self.etat = etat; self.message = message; self.reponse = reponse }
}

/// La situation de l'élève devant un travail à rendre.
public struct RemiseLue: Codable, Equatable, Sendable {
    public let travailId: String
    public let titre: String
    /// `aucune`, `brouillon`, `deposee`, `a_refaire`.
    public let etat: String
    public let statut: String?
    public let echeanceJour: String
    public let echeanceHeure: String
    public let delaiAccorde: Bool
    public let peutDeposer: Bool
    public let raisonFermeture: String?
    public let remiseParGroupe: Bool
    public let brouillon: BrouillonCopie?
    public let depots: [AccuseCopie]
    public let nbDepots: Int
    public let retour: RetourCopie?
    public let demandeDelai: DelaiCopie?

    public init(travailId: String, titre: String = "", etat: String = "aucune", statut: String? = nil, echeanceJour: String = "", echeanceHeure: String = "",
                delaiAccorde: Bool = false, peutDeposer: Bool = false, raisonFermeture: String? = nil, remiseParGroupe: Bool = false,
                brouillon: BrouillonCopie? = nil, depots: [AccuseCopie] = [], nbDepots: Int = 0, retour: RetourCopie? = nil, demandeDelai: DelaiCopie? = nil) {
        self.travailId = travailId; self.titre = titre; self.etat = etat; self.statut = statut
        self.echeanceJour = echeanceJour; self.echeanceHeure = echeanceHeure; self.delaiAccorde = delaiAccorde
        self.peutDeposer = peutDeposer; self.raisonFermeture = raisonFermeture; self.remiseParGroupe = remiseParGroupe
        self.brouillon = brouillon; self.depots = depots; self.nbDepots = nbDepots; self.retour = retour; self.demandeDelai = demandeDelai
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        travailId = try c.decode(String.self, forKey: .travailId)
        titre = try c.decodeIfPresent(String.self, forKey: .titre) ?? ""
        etat = try c.decodeIfPresent(String.self, forKey: .etat) ?? "aucune"
        statut = try c.decodeIfPresent(String.self, forKey: .statut)
        echeanceJour = try c.decodeIfPresent(String.self, forKey: .echeanceJour) ?? ""
        echeanceHeure = try c.decodeIfPresent(String.self, forKey: .echeanceHeure) ?? ""
        delaiAccorde = try c.decodeIfPresent(Bool.self, forKey: .delaiAccorde) ?? false
        peutDeposer = try c.decodeIfPresent(Bool.self, forKey: .peutDeposer) ?? false
        raisonFermeture = try c.decodeIfPresent(String.self, forKey: .raisonFermeture)
        remiseParGroupe = try c.decodeIfPresent(Bool.self, forKey: .remiseParGroupe) ?? false
        brouillon = try c.decodeIfPresent(BrouillonCopie.self, forKey: .brouillon)
        depots = try c.decodeIfPresent([AccuseCopie].self, forKey: .depots) ?? []
        nbDepots = try c.decodeIfPresent(Int.self, forKey: .nbDepots) ?? 0
        retour = try c.decodeIfPresent(RetourCopie.self, forKey: .retour)
        demandeDelai = try c.decodeIfPresent(DelaiCopie.self, forKey: .demandeDelai)
    }
}

/// Corps d'un brouillon ou d'un dépôt (sans fichier : les pièces se déposent sur le web).
public struct CorpsCopie: Codable, Equatable, Sendable {
    public let texte: String?
    public let commentaire: String?
    public init(texte: String? = nil, commentaire: String? = nil) { self.texte = texte; self.commentaire = commentaire }
}

public struct CorpsDelai: Codable, Equatable, Sendable {
    public let message: String?
    public init(message: String? = nil) { self.message = message }
}

public extension ApiClient {
    // MARK: Rendre un travail (cahier de textes, socle 20, lot C5)

    /// Mon agenda sur la période : les travaux à rendre en ligne s'en déduisent (`RemiseCopie.aRendre`).
    func agendaRemises(du: String, au: String) async throws -> AgendaRemises {
        try await get("/cahier/c3/agenda?du=\(q(du))&au=\(q(au))")
    }

    func remise(_ travailId: String) async throws -> RemiseLue { try await get("/cahier/c5/travaux/\(seg(travailId))/remise") }

    /// Enregistre le brouillon (seul le dépôt compte).
    func enregistrerBrouillon(_ travailId: String, _ corps: CorpsCopie, cle: String? = nil) async throws -> RemiseLue {
        try decoder(try await envoyer("PUT", "/cahier/c5/travaux/\(seg(travailId))/brouillon", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    /// Dépose la copie : horodatée par le serveur, accusé de réception rendu (201).
    func deposerCopie(_ travailId: String, _ corps: CorpsCopie, cle: String? = nil) async throws -> AccuseCopie {
        try decoder(try await envoyer("POST", "/cahier/c5/travaux/\(seg(travailId))/depot", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    /// Demande un délai supplémentaire ; le professeur répond.
    func demanderDelai(_ travailId: String, message: String, cle: String? = nil) async throws -> DelaiCopie {
        let m = message.trimmingCharacters(in: .whitespacesAndNewlines)
        return try decoder(try await envoyer("POST", "/cahier/c5/travaux/\(seg(travailId))/delai", corps: try Self.encodeur.encode(CorpsDelai(message: m.isEmpty ? nil : m)), cle: cle))
    }
}
