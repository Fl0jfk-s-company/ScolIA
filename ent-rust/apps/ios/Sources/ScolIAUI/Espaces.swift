#if os(iOS)
import ScolIACore
import SwiftUI
import UniformTypeIdentifiers

/// Où l'on est : un espace et, éventuellement, un dossier.
private struct LieuEspace: Hashable {
    let espaceId: String
    let dossierId: String?
    let titre: String
}

/// Espaces de travail des personnels (socle 32), miroir de `Espaces.kt`.
struct EcranEspaces: View {
    let modele: AppModele

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "espaces", charger: {
                _ = try await modele.client!.ouvrirMonEspace()
                return Lecture(valeur: try await modele.client!.espaces(), horsLigne: false, horodatage: Date())
            }) { (liste: [EspaceTravail], _) in
                ForEach(liste) { e in
                    NavigationLink {
                        DossierOuvert(modele: modele, lieu: LieuEspace(espaceId: e.id, dossierId: nil, titre: e.libelle))
                    } label: {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(e.libelle).font(.headline)
                            Text(e.typeEspace == "personnel" ? "Personnel" : "\(e.nbMembres) membre(s)")
                                .font(.subheadline).foregroundStyle(.secondary)
                        }
                        .accessibilityElement(children: .combine)
                    }
                }
            }
        }
        .navigationTitle("Mes espaces")
    }
}

/// Un fichier prêt à être enregistré par le sélecteur du système.
private struct FichierExporte: FileDocument {
    static var readableContentTypes: [UTType] { [.data] }
    let donnees: Data
    init(donnees: Data) { self.donnees = donnees }
    init(configuration: ReadConfiguration) throws { donnees = configuration.file.regularFileContents ?? Data() }
    func fileWrapper(configuration: WriteConfiguration) throws -> FileWrapper { FileWrapper(regularFileWithContents: donnees) }
}

private struct DossierOuvert: View {
    let modele: AppModele
    let lieu: LieuEspace
    @State private var version = 0
    @State private var occupe = false
    @State private var message: String?
    @State private var erreur: String?
    @State private var choixFichier = false
    @State private var nouveauDossier = false
    @State private var nomDossier = ""
    @State private var exporte: FichierExporte?
    @State private var nomExporte = ""
    @State private var enregistrement = false
    @State private var aPartager: FichierEspace?

    var body: some View {
        List {
            if let m = message { Text(m) }
            if let e = erreur { MessageErreur(texte: e) }
            if occupe { ProgressView("Un instant…") }
            Chargeur(modele: modele, cle: "contenu-\(lieu.espaceId)-\(lieu.dossierId ?? "")#\(version)", charger: {
                Lecture(valeur: try await modele.client!.contenuEspace(lieu.espaceId, dossier: lieu.dossierId), horsLigne: false, horodatage: Date())
            }) { (c: ContenuEspace, _) in
                if c.peutEcrire {
                    Section {
                        Button("Envoyer un fichier") { choixFichier = true }.disabled(occupe)
                        Button("Nouveau dossier") { nomDossier = ""; nouveauDossier = true }.disabled(occupe)
                    }
                }
                if c.dossiers.isEmpty && c.elements.isEmpty { Text("Dossier vide.") }
                ForEach(c.dossiers) { d in
                    NavigationLink {
                        DossierOuvert(modele: modele, lieu: LieuEspace(espaceId: lieu.espaceId, dossierId: d.id, titre: d.nom))
                    } label: {
                        Label("\(d.nom) (\(d.nbElements))", systemImage: "folder")
                    }
                }
                ForEach(c.elements) { f in
                    VStack(alignment: .leading, spacing: 4) {
                        Text(f.nom).font(.headline)
                        Text(Espaces.detail(f)).font(.subheadline).foregroundStyle(.secondary)
                        if f.etat != "analyse" {
                            HStack {
                                Button("Enregistrer") { enregistrer(f) }.disabled(occupe)
                                if c.role != nil { Button("Partager") { aPartager = f }.disabled(occupe) }
                            }
                            .buttonStyle(.borderless)
                        }
                    }
                }
            }
        }
        .navigationTitle(lieu.titre)
        .masqueSiCapture()
        .fileImporter(isPresented: $choixFichier, allowedContentTypes: [.data]) { r in
            if case .success(let url) = r { envoyer(url) }
        }
        .fileExporter(isPresented: $enregistrement, document: exporte, contentType: .data, defaultFilename: nomExporte) { r in
            if case .success = r { message = "« \(nomExporte) » enregistré." }
            exporte = nil
        }
        .alert("Nouveau dossier", isPresented: $nouveauDossier) {
            TextField("Nom", text: $nomDossier)
            Button("Créer") { creerDossier() }
            Button("Annuler", role: .cancel) {}
        }
        .sheet(item: $aPartager) { f in
            PartageFichier(modele: modele, fichier: f) { c in
                aPartager = nil
                partager(f, avec: c)
            }
        }
    }

    /// Une action à la fois ; les erreurs du serveur sont dites telles quelles.
    private func lancer(_ action: @escaping @MainActor () async throws -> String?) {
        guard !occupe else { return }
        occupe = true
        message = nil
        erreur = nil
        Task { @MainActor in
            defer { occupe = false }
            do {
                message = try await action()
                version += 1
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch ErreurApi.horsLigne {
                erreur = "Pas de réseau : rien n'a été envoyé ni enregistré."
            } catch {
                erreur = error.localizedDescription
            }
        }
    }

    private func enregistrer(_ f: FichierEspace) {
        lancer {
            exporte = FichierExporte(donnees: try await modele.client!.octetsFichierEspace(f.id))
            nomExporte = f.nom
            enregistrement = true
            return nil
        }
    }

    private func envoyer(_ url: URL) {
        lancer {
            let ouvert = url.startAccessingSecurityScopedResource()
            defer { if ouvert { url.stopAccessingSecurityScopedResource() } }
            let nom = url.lastPathComponent
            let taille = (try url.resourceValues(forKeys: [.fileSizeKey])).fileSize ?? 0
            if let m = Espaces.refus(nom: nom, taille: taille) {
                erreur = m
                return nil
            }
            let octets = try Data(contentsOf: url)
            let mime = UTType(filenameExtension: url.pathExtension)?.preferredMIMEType
            try await modele.client!.envoyerFichierEspace(lieu.espaceId, dossier: lieu.dossierId, nom: nom, mime: mime, octets: octets)
            return "« \(nom) » envoyé. L'antivirus le vérifie avant qu'il soit visible des autres."
        }
    }

    private func creerDossier() {
        let nom = nomDossier.trimmingCharacters(in: .whitespaces)
        guard !nom.isEmpty else { return }
        lancer {
            _ = try await modele.client!.creerDossierEspace(lieu.espaceId, parent: lieu.dossierId, nom: nom)
            return "Dossier créé."
        }
    }

    private func partager(_ f: FichierEspace, avec c: CollegueEspace) {
        lancer {
            try await modele.client!.partagerFichierEspace(f.id, personne: c.personneId, droit: "lecture")
            return "Partagé en lecture avec \(c.nomAffiche)."
        }
    }
}

private struct PartageFichier: View {
    let modele: AppModele
    let fichier: FichierEspace
    let choisir: (CollegueEspace) -> Void
    @Environment(\.dismiss) private var fermer
    @State private var recherche = ""
    @State private var trouves: [CollegueEspace] = []
    @State private var erreur: String?

    var body: some View {
        NavigationStack {
            Form {
                TextField("Nom du collègue", text: $recherche).autocorrectionDisabled()
                Button("Chercher") { chercher() }.disabled(recherche.trimmingCharacters(in: .whitespaces).count < 2)
                if let e = erreur { MessageErreur(texte: e) }
                ForEach(trouves) { c in
                    Button("Partager en lecture avec \(c.nomAffiche)") { choisir(c) }
                }
            }
            .navigationTitle(fichier.nom)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Annuler") { fermer() } } }
        }
    }

    private func chercher() {
        Task { @MainActor in
            do {
                trouves = try await modele.client!.colleguesEspace(recherche)
                erreur = trouves.isEmpty ? "Aucun collègue trouvé." : nil
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}

let ecranEspaces = EcranDeclare(.espaces) { EcranEspaces(modele: $0.modele) }
#endif
