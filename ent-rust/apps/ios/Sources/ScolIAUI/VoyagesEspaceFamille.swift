#if os(iOS)
import PhotosUI
import ScolIACore
import SwiftUI
import UniformTypeIdentifiers

// Espace famille d'une sortie (socle 42), miroir de `famille.rs` : informations de l'organisateur, nouvelles du voyage,
// panier-repas, téléphone et documents demandés pour chacun de mes enfants. Chaque envoi est confirmé.

private struct CiblePiece: Equatable {
    let participant: String
    let prenom: String
    let piece: String
    let libelle: String
}

private enum GesteSortie: Equatable {
    case panier(participant: String, prenom: String, choix: String)
    case telephone(participant: String, prenom: String, numero: String)
    case piece(CiblePiece, FichierVoyage)

    var question: String {
        switch self {
        case .panier(_, let prenom, let choix):
            return choix == "etablissement" ? "Demander le panier de l'établissement pour \(prenom) ?" : "Préparer le repas de \(prenom) à la maison ?"
        case .telephone(_, _, let numero): return numero.isEmpty ? "Effacer votre numéro ?" : "Communiquer le \(numero) aux responsables de la sortie ?"
        case .piece(let c, let f): return "Envoyer « \(f.nom) » (\(c.libelle), \(c.prenom)) ?"
        }
    }
}

struct EcranSortieEnFamille: View {
    let modele: AppModele
    let id: String

    /// Explicite : des états de types privés rendraient l'initialiseur implicite privé à ce fichier.
    init(modele: AppModele, id: String) {
        self.modele = modele
        self.id = id
    }

    @State private var version = 0
    @State private var cible: CiblePiece?
    @State private var importer = false
    @State private var geste: GesteSortie?
    @State private var envoi = false
    @State private var message: String?
    @State private var erreur: String?

    var body: some View {
        List {
            if let message { Section { Text(message) } }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            Chargeur(modele: modele, cle: "sortie-famille-\(id)#\(version)", charger: {
                var page: PageSortieFamille?
                do { page = try await modele.client!.pageSortieFamille(id) } catch ErreurApi.interdit { } catch ErreurApi.introuvable { }
                return Lecture(valeur: page, horsLigne: false, horodatage: Date())
            }) { (page: PageSortieFamille?, _) in
                if let page { contenu(page) } else { Text("Information non disponible.") }
            }
        }
        .navigationTitle("Ma sortie")
        .masqueSiCapture()
        .fileImporter(isPresented: $importer, allowedContentTypes: [.pdf, .jpeg, .png]) { r in
            if case .success(let url) = r, let c = cible { retenir(c, fichierVoyage(url: url)) }
        }
        .confirmationDialog(geste?.question ?? "", isPresented: Binding(get: { geste != nil }, set: { if !$0 { geste = nil } }),
                            titleVisibility: .visible, presenting: geste) { g in
            Button("Envoyer") { Task { await executer(g) } }
            Button("Annuler", role: .cancel) {}
        }
    }

    @ViewBuilder
    private func contenu(_ p: PageSortieFamille) -> some View {
        Section(p.titre) {
            Text(VoyagesGestes.periode(p.debut, p.fin))
            if let l = p.lieu, !l.isEmpty { Text("Lieu : \(l)") }
            if let l = p.pointRendezVous, !l.isEmpty { Text("Rendez-vous : \(l)") }
            if let l = p.consignesTransport, !l.isEmpty { Text("Transport : \(l)") }
            if let c = p.prixCentimes { Text("Participation demandée : \(Voyages.euros(c))") }
            if let m = p.paiementModalites, !m.isEmpty { Text("Paiement : \(m)") }
            if let r = VoyagesGestes.libelleReunion(p.reunion) { Text(r).font(.headline) }
            ForEach(Array(p.etapes.enumerated()), id: \.offset) { _, e in
                Text("\(VoyagesGestes.dateHeure(e.debut)) \(e.lieu ?? "")")
            }
        }
        texteLibre("Programme", p.info.programme)
        texteLibre("Dans la valise", p.info.valise)
        texteLibre("Argent à prévoir", p.info.argentPrevoir)
        NouvellesDuVoyage(modele: modele, sortieId: id)
        ForEach(p.enfants) { e in enfant(p, e) }
    }

    @ViewBuilder
    private func texteLibre(_ titre: String, _ texte: String?) -> some View {
        if let t = texte, !t.isEmpty { Section(titre) { Text(t) } }
    }

    @ViewBuilder
    private func enfant(_ p: PageSortieFamille, _ e: EnfantSortie) -> some View {
        Section("Pour \(e.prenom)") {
            if !e.peutRepondre {
                Text("Les réponses et les documents sont donnés par un responsable légal.")
            } else {
                FichierAOuvrir(modele: modele, libelle: "Voir l'autorisation de sortie du territoire (PDF)", nom: "Autorisation de sortie du territoire.pdf") {
                    try await modele.client!.astEnfantSortie(id, participant: e.participantId)
                }
                if p.info.demanderPanier {
                    Text(VoyagesGestes.libellePanier(e.panier)).font(Academie.police(.footnote))
                    if p.reponsesOuvertes {
                        Button("Panier préparé par l'établissement") {
                            geste = .panier(participant: e.participantId, prenom: e.prenom, choix: "etablissement")
                        }
                        .disabled(envoi)
                        Button("Repas préparé à la maison") {
                            geste = .panier(participant: e.participantId, prenom: e.prenom, choix: "famille")
                        }
                        .disabled(envoi)
                    }
                }
                if p.info.demanderTelephone {
                    TelephoneDeSortie(initial: e.telephone ?? "", envoi: envoi) { numero in
                        message = nil
                        if VoyagesGestes.telephoneRecevable(numero) {
                            erreur = nil
                            geste = .telephone(participant: e.participantId, prenom: e.prenom,
                                               numero: numero.trimmingCharacters(in: .whitespaces))
                        } else {
                            erreur = "Numéro de téléphone invalide."
                        }
                    }
                }
                ForEach(p.pieces) { piece in ligne(p, e, piece) }
            }
        }
    }

    @ViewBuilder
    private func ligne(_ p: PageSortieFamille, _ e: EnfantSortie, _ piece: PieceDemandeeVoyage) -> some View {
        let depot = e.depots.first { $0.pieceId == piece.id }
        let c = CiblePiece(participant: e.participantId, prenom: e.prenom, piece: piece.id, libelle: piece.libelle)
        VStack(alignment: .leading, spacing: 6) {
            Text(piece.libelle).font(Academie.police(.headline))
            if let t = piece.consigne, !t.isEmpty { Text(t).font(Academie.police(.subheadline)) }
            if let d = piece.dateLimite { Text("Pour le \(dateFr(d))").font(Academie.police(.subheadline)) }
            Text(depot.map { "Reçu le \(VoyagesGestes.dateHeure($0.deposeLe))" } ?? "À déposer").font(Academie.police(.subheadline)).foregroundStyle(.secondary)
            if let nom = depot?.nom {
                FichierAOuvrir(modele: modele, libelle: "Revoir \(nom)", nom: nom) {
                    try await modele.client!.relirePieceSortie(id, participant: c.participant, piece: c.piece)
                }
            }
            if p.reponsesOuvertes {
                Button("Choisir un PDF ou une image") { cible = c; importer = true }
                    .buttonStyle(.borderless)
                    .disabled(envoi)
                PhotoDeDocument(envoi: envoi) { donnees in
                    retenir(c, donnees.flatMap { fichierVoyage(nom: "document.jpg", donnees: $0) })
                }
            }
        }
    }

    private func retenir(_ c: CiblePiece, _ f: FichierVoyage?) {
        message = nil
        if let f {
            erreur = nil
            geste = .piece(c, f)
        } else {
            erreur = messageFichierVoyageRefuse
        }
    }

    @MainActor
    private func executer(_ g: GesteSortie) async {
        envoi = true
        message = nil
        erreur = nil
        defer { envoi = false }
        let sortie = id
        erreur = await envoiVoyage(modele) {
            let client = modele.client!
            switch g {
            case .panier(let participant, _, let choix):
                try await modele.cles.executer("sortie-panier:\(participant):\(choix)") { k in
                    try await client.choisirPanierSortie(sortie, participant: participant, panier: choix, cle: k)
                }
                message = choix == "etablissement" ? "Panier préparé par l'établissement : noté." : "Repas préparé par la famille : noté."
            case .telephone(let participant, _, let numero):
                try await modele.cles.executer("sortie-telephone:\(participant):\(numero)") { k in
                    try await client.donnerTelephoneSortie(sortie, participant: participant, telephone: numero, cle: k)
                }
                message = "Téléphone enregistré."
            case .piece(let c, let f):
                try await modele.cles.executer("sortie-piece:\(c.participant):\(c.piece):\(f.octets.hashValue)") { k in
                    try await client.deposerPieceSortie(sortie, participant: c.participant, piece: c.piece, f, cle: k)
                }
                message = "Document envoyé."
            }
            version += 1
        }
    }
}

private struct TelephoneDeSortie: View {
    let envoi: Bool
    let enregistrer: (String) -> Void
    @State private var numero: String

    init(initial: String, envoi: Bool, enregistrer: @escaping (String) -> Void) {
        self.envoi = envoi
        self.enregistrer = enregistrer
        _numero = State(initialValue: initial)
    }

    var body: some View {
        VStack(alignment: .leading) {
            TextField("Votre téléphone pendant la sortie", text: $numero)
                .keyboardType(.phonePad)
                .textContentType(.telephoneNumber)
            Text("Communiqué aux seuls responsables et accompagnateurs de la sortie.").font(Academie.police(.footnote)).foregroundStyle(.secondary)
            Button("Enregistrer le téléphone") { enregistrer(numero) }
                .buttonStyle(.borderless)
                .disabled(envoi)
        }
    }
}

private struct PhotoDeDocument: View {
    let envoi: Bool
    let choisie: (Data?) -> Void
    @State private var photo: PhotosPickerItem?

    var body: some View {
        PhotosPicker("Choisir une photo", selection: $photo, matching: .images)
            .buttonStyle(.borderless)
            .disabled(envoi)
            .onChange(of: photo) { _, item in
                guard let item else { return }
                Task { @MainActor in
                    let d = try? await item.loadTransferable(type: Data.self)
                    photo = nil
                    choisie(d)
                }
            }
    }
}

/// Le fil de cette sortie tel que la famille le voit ; rien tant que rien n'est publié.
private struct NouvellesDuVoyage: View {
    let modele: AppModele
    let sortieId: String

    var body: some View {
        Chargeur(modele: modele, cle: "nouvelles-\(sortieId)", charger: {
            var journaux: [JournalVoyageFamille] = []
            do { journaux = try await modele.client!.journalVoyagesFamille() } catch ErreurApi.interdit { } catch ErreurApi.introuvable { }
            return Lecture(valeur: journaux.first { $0.sortieId == sortieId }?.publications ?? [], horsLigne: false, horodatage: Date())
        }) { (publications: [PublicationJournal], _) in
            if !publications.isEmpty {
                Section("Nouvelles du voyage") {
                    ForEach(publications) { p in PublicationDuFil(modele: modele, sortieId: sortieId, publication: p) }
                }
            }
        }
    }
}
#endif
