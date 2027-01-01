#if os(iOS)
import PhotosUI
import ScolIACore
import SwiftUI
import UIKit

// Fil du voyage (socle 42), miroir de `fil.rs`. Les familles lisent ; l'équipe ouvre, publie, retire, ferme. Chaque envoi
// est confirmé. Aucune photo n'est gardée sur l'appareil.

/// Un envoi : `nil` si tout s'est bien passé, sinon le message à montrer (refus du serveur tel quel).
@MainActor
func envoiVoyage(_ modele: AppModele, _ bloc: @MainActor () async throws -> Void) async -> String? {
    do {
        try await bloc()
        return nil
    } catch ErreurApi.nonAuthentifie {
        modele.sessionPerdue()
        return ErreurApi.nonAuthentifie.localizedDescription
    } catch ErreurApi.appliTropAncienne(let m) {
        modele.miseAJourRequise = m
        return m
    } catch ErreurApi.horsLigne {
        return "La connexion a échoué : l'envoi n'est peut-être pas enregistré. Vérifiez avant de recommencer."
    } catch {
        return error.localizedDescription
    }
}

struct PublicationDuFil: View {
    let modele: AppModele
    let sortieId: String
    let publication: PublicationJournal

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(VoyagesGestes.titrePublication(publication)).font(Academie.police(.headline))
            if !publication.texte.isEmpty { Text(publication.texte) }
            ForEach(publication.photos, id: \.id) { p in
                PhotoDuFil(modele: modele, sortieId: sortieId, photoId: p.id, nom: p.nom)
            }
            if let m = VoyagesGestes.libelleMasquees(publication) { Text(m).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
        }
    }
}

private struct PhotoDuFil: View {
    let modele: AppModele
    let sortieId: String
    let photoId: String
    let nom: String
    @State private var image: UIImage?
    @State private var indisponible = false

    var body: some View {
        Group {
            if let image {
                Image(uiImage: image).resizable().scaledToFit().accessibilityLabel("Photo du voyage : \(nom)")
            } else if indisponible {
                Text("Photo indisponible.").font(Academie.police(.footnote)).foregroundStyle(.secondary)
            } else {
                ProgressView().accessibilityLabel("Chargement de la photo")
            }
        }
        .task(id: photoId) { @MainActor in
            guard image == nil, let client = modele.client else { return }
            do {
                image = UIImage(data: try await client.photoFilVoyage(sortieId, photo: photoId))
                indisponible = image == nil
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch {
                if Task.isCancelled || error is CancellationError { return }
                indisponible = true
            }
        }
    }
}

/// Redresse, réduit et réencode en JPEG (aucune métadonnée recopiée, dont la position).
private func photoPourLeFil(_ image: UIImage) -> Data? {
    let cote = max(image.size.width, image.size.height) * image.scale
    guard cote > 0 else { return nil }
    let echelle = min(1, CGFloat(BrouillonPublication.photoCoteMax) / cote)
    let taille = CGSize(width: image.size.width * image.scale * echelle, height: image.size.height * image.scale * echelle)
    let format = UIGraphicsImageRendererFormat()
    format.scale = 1
    return UIGraphicsImageRenderer(size: taille, format: format).jpegData(withCompressionQuality: 0.82) { _ in
        image.draw(in: CGRect(origin: .zero, size: taille))
    }
}

private enum GesteFil: Equatable {
    case ouvrir, publier, fermer
    case retirer(String)
    case prevenir(String)

    var question: String {
        switch self {
        case .ouvrir: return "Ouvrir le fil aux familles ?"
        case .publier: return "Publier aux familles des participants ?"
        case .fermer: return "Fermer le fil ? Plus aucune publication ne sera possible."
        case .retirer: return "Retirer cette publication ?"
        case .prevenir: return "Prévenir les familles des participants qu'il y a des nouvelles à lire ?"
        }
    }

    var bouton: String {
        switch self {
        case .ouvrir: return "Ouvrir le fil"
        case .publier: return "Publier"
        case .fermer: return "Fermer le fil"
        case .retirer: return "Retirer"
        case .prevenir: return "Prévenir"
        }
    }
}

struct EcranFilVoyage: View {
    let modele: AppModele
    let id: String

    /// Explicite : des états de types privés rendraient l'initialiseur implicite privé à ce fichier.
    init(modele: AppModele, id: String) {
        self.modele = modele
        self.id = id
    }

    @State private var version = 0
    @State private var brouillon = BrouillonPublication()
    @State private var choix: PhotosPickerItem?
    @State private var preparation = false
    @State private var eleves: [ParticipantVoyage]?
    @State private var erreurEleves: String?
    @State private var geste: GesteFil?
    @State private var envoi = false
    @State private var message: String?
    @State private var erreur: String?

    var body: some View {
        List {
            if let message { Section { Text(message) } }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            Chargeur(modele: modele, cle: "fil-\(id)#\(version)", charger: {
                var fil: FilVoyage?
                do { fil = try await modele.client!.filVoyage(id) } catch ErreurApi.interdit { } catch ErreurApi.introuvable { }
                return Lecture(valeur: fil, horsLigne: false, horodatage: Date())
            }) { (fil: FilVoyage?, _) in
                if let fil { contenu(fil) } else { Text("Le fil de ce voyage ne vous est pas accessible.") }
            }
        }
        .navigationTitle("Fil du voyage")
        .masqueSiCapture()
        .onChange(of: choix) { _, item in
            guard let item else { return }
            // Avant toute lecture : rien de ce qui a été déclaré pour la photo précédente ne vaut pour la nouvelle.
            brouillon.changerPhoto(nil)
            preparation = true
            erreur = nil
            Task { @MainActor in
                defer { preparation = false; choix = nil }
                if let d = try? await item.loadTransferable(type: Data.self), let image = UIImage(data: d), let jpeg = photoPourLeFil(image) {
                    brouillon.changerPhoto(PhotoBrouillon(nom: "voyage-\(Int(Date().timeIntervalSince1970)).jpg", octets: jpeg))
                    await chargerEleves()
                } else {
                    erreur = "Photo illisible."
                }
            }
        }
        .confirmationDialog(geste?.question ?? "", isPresented: Binding(get: { geste != nil }, set: { if !$0 { geste = nil } }),
                            titleVisibility: .visible, presenting: geste) { g in
            Button(g.bouton) { Task { await executer(g) } }
            Button("Annuler", role: .cancel) {}
        }
    }

    @ViewBuilder
    private func contenu(_ fil: FilVoyage) -> some View {
        let ouvert = fil.actif && fil.fermeLe == nil
        Section {
            Text("Les familles des participants lisent ici les nouvelles du voyage.").font(Academie.police(.footnote))
            if fil.fermeLe != nil {
                Text("Le fil est fermé.")
            } else if !fil.actif {
                Button("Ouvrir le fil") { geste = .ouvrir }.disabled(envoi)
            }
        }
        Section("Publications") {
            if fil.publications.isEmpty { Text("Aucune publication.") }
            ForEach(fil.publications) { p in
                VStack(alignment: .leading) {
                    PublicationDuFil(modele: modele, sortieId: id, publication: p)
                    if p.retiree != true && ouvert {
                        Button("Prévenir les familles") { geste = .prevenir(p.id) }
                            .buttonStyle(.borderless)
                            .disabled(envoi)
                    }
                    if p.retiree != true {
                        Button("Retirer la publication", role: .destructive) { geste = .retirer(p.id) }
                            .buttonStyle(.borderless)
                            .disabled(envoi)
                    }
                }
            }
        }
        if ouvert {
            redaction
            Section { Button("Fermer le fil", role: .destructive) { geste = .fermer }.disabled(envoi) }
        }
    }

    @ViewBuilder
    private var redaction: some View {
        Section("Nouvelle publication") {
            Picker("Type", selection: Binding(get: { brouillon.nature }, set: { brouillon.changerNature($0) })) {
                ForEach(BrouillonPublication.natures, id: \.code) { n in Text(n.libelle).tag(n.code) }
            }
            TextField("Nouvelle aux familles", text: $brouillon.texte, axis: .vertical).lineLimit(3...8)
            if !brouillon.estPoint {
                PhotosPicker(brouillon.photo == nil ? "Ajouter une photo (facultatif)" : "Changer de photo", selection: $choix, matching: .images)
                    .disabled(envoi || preparation)
            }
            if preparation { Text("Préparation de la photo…") }
            if let p = brouillon.photo {
                if let image = UIImage(data: p.octets) {
                    Image(uiImage: image).resizable().scaledToFit().frame(maxHeight: 220).accessibilityLabel("Photo choisie")
                }
                Button("Retirer la photo") { brouillon.changerPhoto(nil) }.disabled(envoi)
                Toggle("Aucun élève n'est identifiable sur la photo", isOn: $brouillon.aucunEleveIdentifiable)
            }
        }
        if brouillon.photo != nil && !brouillon.aucunEleveIdentifiable {
            Section("Élèves visibles sur la photo") {
                if let e = erreurEleves {
                    MessageErreur(texte: e)
                    Button("Réessayer") { Task { await chargerEleves() } }
                } else if let l = eleves {
                    ForEach(l) { e in
                        Toggle("\(e.prenom) \(e.nom)", isOn: Binding(
                            get: { brouillon.eleves.contains(e.eleveId) },
                            set: { if $0 { brouillon.eleves.insert(e.eleveId) } else { brouillon.eleves.remove(e.eleveId) } }))
                    }
                } else {
                    ProgressView().accessibilityLabel("Chargement de la liste")
                }
            }
        }
        Section {
            Button("Publier") {
                message = nil
                erreur = brouillon.probleme
                if erreur == nil { geste = .publier }
            }
            .disabled(envoi || preparation)
        }
    }

    /// La liste nominative n'est lue que lorsqu'une photo la rend nécessaire.
    @MainActor
    private func chargerEleves() async {
        guard eleves == nil, let client = modele.client else { return }
        erreurEleves = nil
        erreurEleves = await envoiVoyageLecture(modele) { eleves = VoyagesGestes.marquables(try await client.participantsVoyage(id)) }
    }

    @MainActor
    private func executer(_ g: GesteFil) async {
        envoi = true
        message = nil
        erreur = nil
        defer { envoi = false }
        let sortie = id
        erreur = await envoiVoyage(modele) {
            let client = modele.client!
            switch g {
            case .ouvrir:
                _ = try await modele.cles.executer("fil-ouvrir:\(sortie)") { k in try await client.ouvrirFilVoyage(sortie, cle: k) }
                message = "Fil ouvert."
            case .fermer:
                _ = try await modele.cles.executer("fil-fermer:\(sortie)") { k in try await client.fermerFilVoyage(sortie, cle: k) }
                brouillon = BrouillonPublication()
                message = "Fil fermé : plus de nouvelle publication."
            case .retirer(let p):
                try await modele.cles.executer("fil-retirer:\(p)") { k in try await client.retirerPublicationVoyage(sortie, publication: p, cle: k) }
                message = "Publication retirée."
            case .prevenir(let p):
                try await modele.cles.executer("fil-prevenir:\(p)") { k in try await client.prevenirPublicationVoyage(sortie, publication: p, cle: k) }
                message = "Familles prévenues."
            case .publier:
                guard let corps = brouillon.corps else { return }
                let intention = "fil-publier:\(sortie):\(corps.hashableIntention)"
                _ = try await modele.cles.executer(intention) { k in try await client.publierFilVoyage(sortie, corps, cle: k) }
                brouillon.apresPublication()
                message = "Publié."
            }
            version += 1
        }
    }
}

@MainActor
private func envoiVoyageLecture(_ modele: AppModele, _ bloc: @MainActor () async throws -> Void) async -> String? {
    do {
        try await bloc()
        return nil
    } catch ErreurApi.nonAuthentifie {
        modele.sessionPerdue()
        return ErreurApi.nonAuthentifie.localizedDescription
    } catch {
        return error.localizedDescription
    }
}
#endif
