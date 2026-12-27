#if os(iOS)
import PhotosUI
import ScolIACore
import SwiftUI
import UIKit
import UniformTypeIdentifiers

// Côté équipe d'une sortie (socle 42) : carte d'assistance (`pieces.rs`) et suivi des signatures avec relance (`suivi.rs`).
// Le serveur décide des droits ; chaque envoi est confirmé.

/// Un fichier du serveur : préparé dans un fichier temporaire protégé, puis ouvert ou enregistré par la feuille système.
struct FichierAOuvrir: View {
    let modele: AppModele
    let libelle: String
    let nom: String
    let charger: () async throws -> Data
    @State private var url: URL?
    @State private var enCours = false
    @State private var erreur: String?

    var body: some View {
        if let url {
            ShareLink(item: url) { Label("Ouvrir ou enregistrer \(nom)", systemImage: "doc") }
                .buttonStyle(.borderless)
        } else {
            Button(enCours ? "Préparation…" : libelle) { Task { await preparer() } }
                .buttonStyle(.borderless)
                .disabled(enCours)
        }
        if let e = erreur { MessageErreur(texte: e) }
    }

    @MainActor
    private func preparer() async {
        enCours = true
        erreur = nil
        defer { enCours = false }
        do {
            let octets = try await charger()
            let dossier = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
            try FileManager.default.createDirectory(at: dossier, withIntermediateDirectories: true)
            let f = dossier.appendingPathComponent(VoyagesGestes.nomSur(nom))
            try octets.write(to: f, options: [.atomic, .completeFileProtection])
            url = f
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch {
            if Task.isCancelled || error is CancellationError { return }
            erreur = error.localizedDescription
        }
    }
}

/// Une image choisie, redressée et réencodée en JPEG (sans métadonnées) ; un PDF part tel quel.
func fichierVoyage(nom: String, donnees: Data) -> FichierVoyage? {
    if donnees.starts(with: Array("%PDF".utf8)) { return FichierVoyage(nom: nom, octets: donnees) }
    guard let image = UIImage(data: donnees) else { return nil }
    let cote = max(image.size.width, image.size.height) * image.scale
    guard cote > 0 else { return nil }
    let echelle = min(1, 2500 / cote)
    let taille = CGSize(width: image.size.width * image.scale * echelle, height: image.size.height * image.scale * echelle)
    let format = UIGraphicsImageRendererFormat()
    format.scale = 1
    let jpeg = UIGraphicsImageRenderer(size: taille, format: format).jpegData(withCompressionQuality: 0.85) { _ in
        image.draw(in: CGRect(origin: .zero, size: taille))
    }
    return FichierVoyage(nom: (nom as NSString).deletingPathExtension + ".jpg", octets: jpeg)
}

/// Lit un fichier choisi dans « Fichiers » ; `nil` s'il est illisible, trop lourd ou d'un autre type.
func fichierVoyage(url: URL) -> FichierVoyage? {
    let acces = url.startAccessingSecurityScopedResource()
    defer { if acces { url.stopAccessingSecurityScopedResource() } }
    if let n = (try? url.resourceValues(forKeys: [.fileSizeKey]))?.fileSize, n > 3 * FichierVoyage.maxOctets { return nil }
    guard let d = try? Data(contentsOf: url) else { return nil }
    return fichierVoyage(nom: url.lastPathComponent, donnees: d)
}

let messageFichierVoyageRefuse = "Fichier refusé : PDF, JPEG ou PNG, de 10 Mo au plus."

struct EcranCarteAssistance: View {
    let modele: AppModele
    let id: String
    @State private var version = 0
    @State private var fichier: FichierVoyage?
    @State private var photo: PhotosPickerItem?
    @State private var importer = false
    @State private var confirmer = false
    @State private var envoi = false
    @State private var message: String?
    @State private var erreur: String?

    var body: some View {
        List {
            if let message { Section { Text(message) } }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            Chargeur(modele: modele, cle: "carte-\(id)#\(version)", charger: {
                var carte: CarteAssistanceVoyage?
                do { carte = try await modele.client!.carteAssistanceVoyage(id) } catch ErreurApi.interdit { } catch ErreurApi.introuvable { }
                return Lecture(valeur: carte, horsLigne: false, horodatage: Date())
            }) { (carte: CarteAssistanceVoyage?, _) in
                if let carte {
                    Section("Carte d'assistance de l'établissement") {
                        if let nom = carte.nom {
                            FichierAOuvrir(modele: modele, libelle: "Ouvrir la carte (\(nom))", nom: nom) {
                                try await modele.client!.contenuCarteAssistanceVoyage(id)
                            }
                        } else {
                            Text("Aucune carte déposée par l'établissement.")
                        }
                    }
                    if carte.peutDeposer {
                        Section("Déposer ou remplacer la carte (commune à toutes les sorties)") {
                            PhotosPicker("Choisir une photo", selection: $photo, matching: .images).disabled(envoi)
                            Button("Choisir un PDF ou une image") { importer = true }.disabled(envoi)
                            if let f = fichier {
                                Text("Fichier prêt : \(f.nom)")
                                Button("Déposer la carte") { confirmer = true }.disabled(envoi)
                            }
                        }
                    }
                } else {
                    Text("Information non disponible.")
                }
            }
        }
        .navigationTitle("Carte d'assistance")
        .masqueSiCapture()
        .fileImporter(isPresented: $importer, allowedContentTypes: [.pdf, .image]) { r in
            if case .success(let url) = r { retenir(fichierVoyage(url: url)) }
        }
        .onChange(of: photo) { _, item in
            guard let item else { return }
            fichier = nil
            Task { @MainActor in
                defer { photo = nil }
                let d = try? await item.loadTransferable(type: Data.self)
                retenir(d.flatMap { fichierVoyage(nom: "carte-assistance.jpg", donnees: $0) })
            }
        }
        .confirmationDialog("Déposer cette carte pour tout l'établissement ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Déposer") { Task { await deposer() } }
            Button("Annuler", role: .cancel) {}
        } message: {
            Text("Elle remplace la carte en place pour toutes les sorties.")
        }
    }

    private func retenir(_ f: FichierVoyage?) {
        message = nil
        fichier = f
        erreur = f == nil ? messageFichierVoyageRefuse : nil
    }

    @MainActor
    private func deposer() async {
        guard let f = fichier else { return }
        envoi = true
        message = nil
        erreur = nil
        defer { envoi = false }
        let sortie = id
        erreur = await envoiVoyage(modele) {
            let client = modele.client!
            _ = try await modele.cles.executer("carte:\(sortie):\(f.octets.hashValue)") { k in
                try await client.deposerCarteAssistanceVoyage(sortie, f, cle: k)
            }
            fichier = nil
            message = "Carte d'assistance enregistrée."
            version += 1
        }
    }
}

/// Participants d'une sortie : état « bloqué » (sans motif) et mention « pièce d'identité vue » (aucune photo, aucune copie).
struct EcranParticipantsPieces: View {
    let modele: AppModele
    let id: String
    @State private var version = 0
    @State private var geste: (participant: ParticipantVoyage, code: String)?
    @State private var envoi = false
    @State private var message: String?
    @State private var erreur: String?

    var body: some View {
        List {
            Section { Text("Notez « pièce d'identité vue » lors du contrôle : aucune photo, aucune copie.").font(.footnote) }
            if let message { Section { Text(message) } }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            Chargeur(modele: modele, cle: "participants-\(id)#\(version)", charger: {
                var liste: [ParticipantVoyage]?
                do { liste = try await modele.client!.participantsVoyage(id) } catch ErreurApi.interdit { } catch ErreurApi.introuvable { }
                return Lecture(valeur: liste, horsLigne: false, horodatage: Date())
            }) { (liste: [ParticipantVoyage]?, _) in
                if let liste {
                    if liste.isEmpty { Text("Aucun participant.") }
                    ForEach(liste) { p in
                        VStack(alignment: .leading, spacing: 6) {
                            Ligne(titre: "\(p.prenom) \(p.nom)", detail: VoyagesGestes.detailParticipant(p))
                            ForEach(VoyagesGestes.piecesIdentite, id: \.code) { t in
                                Button("Vue : \(t.libelle)") { geste = (p, t.code) }
                                    .buttonStyle(.borderless)
                                    .disabled(envoi)
                            }
                        }
                    }
                } else {
                    Text("La liste des participants ne vous est pas accessible.")
                }
            }
        }
        .navigationTitle("Participants")
        .masqueSiCapture()
        .confirmationDialog(geste.map { VoyagesGestes.questionPieceVue($0.participant, $0.code) } ?? "",
                            isPresented: Binding(get: { geste != nil }, set: { if !$0 { geste = nil } }),
                            titleVisibility: .visible) {
            Button("Confirmer") {
                if let g = geste { Task { await noter(g.participant, g.code) } }
            }
            Button("Annuler", role: .cancel) {}
        }
    }

    @MainActor
    private func noter(_ p: ParticipantVoyage, _ code: String) async {
        envoi = true
        message = nil
        erreur = nil
        defer { envoi = false }
        let sortie = id
        erreur = await envoiVoyage(modele) {
            let client = modele.client!
            try await modele.cles.executer("voyage-piece-vue:\(sortie):\(p.id):\(code)") { k in
                try await client.noterPieceVue(sortie, participant: p.id, type: code, cle: k)
            }
            message = "Pièce d'identité vue notée pour \(p.prenom)."
            version += 1
        }
    }
}

struct EcranSuiviSignatures: View {
    let modele: AppModele
    let id: String
    @State private var version = 0
    @State private var filtre = "tous"
    @State private var apercu: ApercuRelanceVoyage?
    @State private var envoi = false
    @State private var message: String?
    @State private var erreur: String?

    var body: some View {
        List {
            if let message { Section { Text(message) } }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            Chargeur(modele: modele, cle: "suivi-\(id)#\(version)", charger: {
                var suivi: SuiviSignatures?
                do { suivi = try await modele.client!.suiviSignaturesVoyage(id) } catch ErreurApi.interdit { } catch ErreurApi.introuvable { }
                return Lecture(valeur: suivi, horsLigne: false, horodatage: Date())
            }) { (suivi: SuiviSignatures?, recharger) in
                if let suivi {
                    if let campagne = suivi.campagne {
                        contenu(suivi, ouverte: campagne.statut == "ouverte")
                    } else {
                        Text("Le suivi commence avec la campagne d'autorisations.")
                    }
                    Button("Actualiser") { apercu = nil; recharger() }
                } else {
                    Text("Le suivi des signatures ne vous est pas accessible.")
                }
            }
        }
        .navigationTitle("Signatures")
        .masqueSiCapture()
    }

    @ViewBuilder
    private func contenu(_ suivi: SuiviSignatures, ouverte: Bool) -> some View {
        Section {
            Text(VoyagesGestes.bilanSuivi(suivi.lignes))
            Picker("Afficher", selection: $filtre) {
                ForEach(VoyagesGestes.filtresSuivi, id: \.code) { f in Text(f.libelle).tag(f.code) }
            }
        }
        if ouverte {
            Section("Relance") {
                if let a = apercu {
                    Text(VoyagesGestes.texteApercu(a))
                    if a.destinatairesSansCompte > 0 {
                        Text("\(a.destinatairesSansCompte) responsable(s) sans compte : à relancer par courrier.").font(Academie.police(.footnote))
                    }
                    if a.destinatairesComptes > 0 {
                        Button("Confirmer la relance") { Task { await relancer() } }.disabled(envoi)
                    }
                    Button("Fermer", role: .cancel) { apercu = nil }.disabled(envoi)
                } else {
                    Button("Préparer une relance") { Task { await preparer() } }.disabled(envoi)
                }
            }
        }
        Section("Élèves") {
            let visibles = suivi.lignes.filter { VoyagesGestes.garder($0, filtre) }
            if visibles.isEmpty { Text("Aucun élève dans ce cas.") }
            ForEach(visibles) { l in
                Ligne(titre: "\(l.prenom) \(l.nom)", detail: VoyagesGestes.detailSuivi(l), droite: l.classe)
            }
        }
    }

    @MainActor
    private func preparer() async {
        envoi = true
        message = nil
        erreur = nil
        defer { envoi = false }
        let sortie = id
        erreur = await envoiVoyage(modele) { apercu = try await modele.client!.apercuRelanceVoyage(sortie) }
    }

    @MainActor
    private func relancer() async {
        envoi = true
        message = nil
        erreur = nil
        defer { envoi = false }
        let sortie = id
        erreur = await envoiVoyage(modele) {
            let client = modele.client!
            let r: ApercuRelanceVoyage = try await modele.cles.executer("voyage-relance:\(sortie)") { k in
                try await client.relancerSignaturesVoyage(sortie, cle: k)
            }
            apercu = nil
            message = "Relance envoyée à \(r.destinatairesComptes) compte(s)."
            version += 1
        }
    }
}
#endif
