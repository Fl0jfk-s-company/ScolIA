#if os(iOS)
import PDFKit
import ScolIACore
import SwiftUI

/// Bulletins scolaires de l'enfant (socle 23), miroir de `BulletinsScolaires.kt`, en lecture seule : les versions publiées,
/// puis le bulletin figé. Le PDF s'ouvre dans l'appli ; une demande d'explication peut être posée. Rien en cache hors ligne.
struct EcranBulletins: View {
    let modele: AppModele
    /// Compte élève : ses propres bulletins ; `nil` pour une famille, qui choisit l'enfant.
    var eleveId: String?
    @State private var ouvert: String?

    var body: some View {
        if let id = ouvert {
            DetailBulletinEcran(modele: modele, id: id) { ouvert = nil }
        } else {
            liste
        }
    }

    private var liste: some View {
        Group {
            if let eleveId {
                liste(eleveId: eleveId, prenom: nil)
            } else {
                AvecEnfants(modele: modele, rubrique: "notes") { enfant in liste(eleveId: enfant.id, prenom: enfant.prenom) }
            }
        }
        .navigationTitle("Bulletins")
        .masqueSiCapture()
    }

    private func liste(eleveId: String, prenom: String?) -> some View {
        List {
            Chargeur(modele: modele, cle: "bulletins-\(eleveId)", charger: {
                Lecture(valeur: BulletinsScolaires.ordonner(try await modele.client!.bulletinsEleve(eleveId)), horsLigne: false, horodatage: Date())
            }) { bulletins, _ in
                if bulletins.isEmpty { Text("Aucun bulletin publié" + (prenom.map { " pour \($0)" } ?? "") + ".") }
                ForEach(bulletins) { b in
                    Button { ouvert = b.id } label: {
                        Ligne(titre: BulletinsScolaires.titre(b), detail: BulletinsScolaires.detail(b))
                    }
                    .buttonStyle(.plain)
                }
            }
            SectionAppelEcoleFamille(modele: modele, eleveId: eleveId)
            PhotosFamilleEcole(modele: modele, eleveId: eleveId)
            // Livret du premier degré : la section n'apparaît que s'il y a une période validée.
            Chargeur(modele: modele, cle: "livret-\(eleveId)", charger: {
                Lecture(valeur: try await modele.client!.livretFamille(eleveId), horsLigne: false, horodatage: Date())
            }) { periodes, _ in
                if !periodes.isEmpty {
                    NavigationLink("Voir le livret en PDF") {
                        PdfBulletin(modele: modele, id: eleveId, titre: "Livret scolaire") { try await $0.livretFamillePdf(eleveId) }
                    }
                }
                ForEach(Array(periodes.enumerated()), id: \.offset) { _, p in
                    Section("Livret scolaire · \(p.periode) · \(p.annee)") {
                        ForEach(Array(p.domaines.enumerated()), id: \.offset) { _, d in
                            Ligne(titre: d.domaine, detail: d.maitrise)
                        }
                        if let a = p.appreciation, !a.isEmpty { Text(a) }
                    }
                }
            }
        }
    }
}

private struct DetailBulletinEcran: View {
    let modele: AppModele
    let id: String
    let retour: () -> Void

    var body: some View {
        List {
            Section { Button("Retour aux bulletins", action: retour) }
            Chargeur(modele: modele, cle: "bulletin-detail-\(id)", charger: {
                Lecture(valeur: try await modele.client!.detailBulletin(id), horsLigne: false, horodatage: Date())
            }) { d, _ in
                Section("\(d.contenu.periodeLibelle ?? "") · \(d.contenu.elevePrenom ?? "")") {
                    if let c = d.contenu.classe { Text(c).foregroundStyle(.secondary) }
                    ForEach(BulletinsScolaires.synthese(d.contenu), id: \.self) { Text($0) }
                }
                Section {
                    ForEach(Array((d.contenu.lignes ?? []).enumerated()), id: \.offset) { _, l in
                        VStack(alignment: .leading) {
                            Ligne(titre: BulletinsScolaires.matiere(l), detail: BulletinsScolaires.ligne(l, d.contenu.presentation))
                            if let t = BulletinsScolaires.travaille(l) {
                                Text(t).font(Academie.police(.footnote)).foregroundStyle(.secondary)
                            }
                            if let a = l.appreciation?.trimmingCharacters(in: .whitespacesAndNewlines), !a.isEmpty {
                                Text(a).font(Academie.police(.footnote)).foregroundStyle(.secondary)
                            }
                        }
                    }
                }
            }
            Section {
                NavigationLink("Voir le bulletin en PDF") { PdfBulletin(modele: modele, id: id) }
            }
            DemandesBulletin(modele: modele, id: id)
        }
        .navigationTitle("Bulletin")
        .masqueSiCapture()
    }
}

/// Mes demandes d'explication sur ce bulletin, leurs réponses, et le formulaire pour en poser une (avec confirmation).
private struct DemandesBulletin: View {
    let modele: AppModele
    let id: String
    @State private var cible = "appreciation"
    @State private var matiere = ""
    @State private var message = ""
    @State private var confirmer = false
    @State private var envoi = false
    @State private var erreur: String?
    @State private var version = 0

    var body: some View {
        Chargeur(modele: modele, cle: "bulletin-demandes-\(id)-\(version)", charger: {
            Lecture(valeur: try await modele.client!.demandesBulletin(id), horsLigne: false, horodatage: Date())
        }) { demandes, _ in
            Section("Une question sur ce bulletin ?") {
                ForEach(demandes) { d in
                    VStack(alignment: .leading) {
                        Ligne(titre: BulletinsScolaires.intitule(d), detail: BulletinsScolaires.etat(d))
                        if let m = d.message { Text(m).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
                        if let r = d.reponse, !r.isEmpty { Text("Réponse : \(r)") }
                    }
                }
            }
        }
        Section {
            Picker("Objet", selection: $cible) {
                ForEach(BulletinsScolaires.cibles, id: \.code) { Text($0.libelle).tag($0.code) }
            }
            TextField("Matière (facultatif)", text: $matiere)
            TextField("Votre question", text: $message, axis: .vertical).lineLimit(3...8)
            Text(BulletinsScolaires.mentionSante).font(Academie.police(.footnote)).foregroundStyle(.secondary)
            if let e = erreur { MessageErreur(texte: e) }
            Button("Envoyer la demande") { confirmer = true }
                .disabled(envoi || BulletinsScolaires.composer(cible: cible, matiere: matiere, message: message) == nil)
        }
        .confirmationDialog("Envoyer cette demande ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Envoyer") { Task { await envoyer() } }
        } message: {
            Text("Elle sera lue par l'établissement, qui vous répondra ici.")
        }
    }

    @MainActor
    private func envoyer() async {
        guard let c = BulletinsScolaires.composer(cible: cible, matiere: matiere, message: message) else { return }
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            _ = try await modele.cles.executer(BulletinsScolaires.intention(id, c)) { (k: String) async throws -> DemandeExplication in
                try await modele.client!.demanderExplication(id, c, cle: k)
            }
            message = ""
            matiere = ""
            version += 1
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch {
            erreur = error.localizedDescription
        }
    }
}

/// Un PDF servi par l'ENT, affiché dans l'appli (en mémoire, aucun partage ni copie durable) sur un geste explicite.
private struct PdfBulletin: View {
    let modele: AppModele
    let id: String
    var titre = "Bulletin"
    var charger_pdf: (@MainActor (ApiClient) async throws -> Data)?
    @State private var pdf: PDFDocument?
    @State private var erreur: String?

    var body: some View {
        Group {
            if let p = pdf {
                VueSurPdf(document: p)
            } else if let e = erreur {
                Form { MessageErreur(texte: e) }
            } else {
                ProgressView("Ouverture du document…")
            }
        }
        .navigationTitle("Bulletin")
        .navigationBarTitleDisplayMode(.inline)
        .masqueSiCapture()
        .task { await charger() }
    }

    @MainActor
    private func charger() async {
        do {
            let client = modele.client!
            let d: Data
            if let charger_pdf { d = try await charger_pdf(client) } else { d = try await client.bulletinPdf(id) }
            if CoffreDocuments.estPdf(d), let p = PDFDocument(data: d) { pdf = p } else { erreur = BulletinsScolaires.messagePdfIllisible }
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch {
            erreur = error.localizedDescription
        }
    }
}

/// Écran du module (registre).
let ecranBulletins = EcranDeclare(.bulletins) { EcranBulletins(modele: $0.modele, eleveId: $0.me.eleveId) }
#endif
