#if os(iOS)
import PDFKit
import ScolIACore
import SwiftUI

/// Les documents à signer (les miens, ou le parapheur), miroir de `SignaturesDocuments.kt`.
struct SectionASigner: View {
    let modele: AppModele
    let parapheur: Bool
    @State private var version = 0
    @State private var annonce: String?

    var body: some View {
        if let a = annonce { Text(a).accessibilityIdentifier("signature-annonce") }
        Chargeur(modele: modele, cle: "signatures-\(parapheur)#\(version)", charger: {
            let l = parapheur ? try await modele.client!.parapheur() : try await modele.client!.documentsASigner()
            return Lecture(valeur: l, horsLigne: false, horodatage: Date())
        }) { (lignes: [LigneASigner], _) in
            if parapheur && lignes.isEmpty { Text("Rien n'attend votre signature.") }
            if !lignes.isEmpty {
                Section("À signer") {
                    ForEach(lignes) { l in
                        LigneSignature(modele: modele, ligne: l) { message in
                            annonce = message
                            version += 1
                        }
                    }
                }
            }
        }
    }
}

private struct LigneSignature: View {
    let modele: AppModele
    let ligne: LigneASigner
    let fait: (String) -> Void
    @State private var pdf: PDFDocument?
    @State private var erreur: String?
    @State private var envoi = false
    @State private var defi: DefiCodeDocument?
    @State private var code = ""
    @State private var refus = false
    @State private var motif = ""

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(ligne.titre).font(Academie.police(.headline))
            if let e = SignaturesDocuments.echeance(ligne) { Text(e).font(Academie.police(.subheadline)).foregroundStyle(.secondary) }
            if let f = ligne.formuleDelegation { Text(f).font(Academie.police(.subheadline)).foregroundStyle(.secondary) }
            if let e = erreur { MessageErreur(texte: e) }
            Button(pdf == nil ? "Lire le document" : "Masquer le document") {
                if pdf != nil { pdf = nil } else {
                    lancer {
                        let d = try await modele.client!.lireDocumentASigner(ligne.signataireId)
                        if CoffreDocuments.estPdf(d), let p = PDFDocument(data: d) { pdf = p } else { erreur = CoffreDocuments.messageIllisible }
                    }
                }
            }
            .buttonStyle(.borderless)
            if let p = pdf { VueSurPdf(document: p).frame(height: 420) }
            if SignaturesDocuments.aLEtablissement(ligne) { Text(SignaturesDocuments.mentionPapier).font(Academie.police(.footnote)) }
            if SignaturesDocuments.parPasskey(ligne) {
                Button("Signer avec ma clé d'accès") {
                    lancer {
                        let d = try await modele.client!.defiSignature(ligne.signataireId)
                        let credential = try await modele.signerDefi(d.options)
                        fait(SignaturesDocuments.message(try await modele.client!.signerParPasskey(defiId: d.defiId, credential: credential)))
                    }
                }
                .buttonStyle(.borderedProminent)
                .disabled(envoi)
            }
            if SignaturesDocuments.parCode(ligne) {
                Button("Recevoir un code") {
                    lancer { defi = try await modele.client!.demanderCodeSignature(ligne.signataireId) }
                }
                .buttonStyle(.borderless)
                .disabled(envoi)
                if let d = defi {
                    Text("Code envoyé à \(d.canalMasque).").font(Academie.police(.footnote))
                    TextField("Code reçu", text: $code).keyboardType(.numberPad).textContentType(.oneTimeCode)
                    Button("Valider le code") {
                        lancer {
                            fait(SignaturesDocuments.message(try await modele.client!.signerParCode(ligne.signataireId, defiId: d.defiId, code: code)))
                        }
                    }
                    .buttonStyle(.borderless)
                    .disabled(envoi || code.isEmpty)
                }
            }
            Button("Refuser", role: .destructive) { refus.toggle() }.buttonStyle(.borderless)
            if refus {
                TextField("Pourquoi refusez-vous ?", text: $motif)
                Button("Confirmer le refus") {
                    if !SignaturesDocuments.motifValide(motif) { erreur = SignaturesDocuments.motifTropCourt } else {
                        lancer {
                            try await modele.client!.refuserSignature(ligne.signataireId, motif: motif)
                            fait("Refus enregistré.")
                        }
                    }
                }
                .buttonStyle(.borderless)
                .disabled(envoi)
            }
        }
    }

    private func lancer(_ action: @escaping @MainActor () async throws -> Void) {
        guard !envoi else { return }
        envoi = true
        erreur = nil
        Task { @MainActor in
            defer { envoi = false }
            do { try await action() } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}

/// Parapheur de la direction.
struct EcranParapheur: View {
    let modele: AppModele
    var body: some View {
        List { SectionASigner(modele: modele, parapheur: true) }
            .navigationTitle("Parapheur")
            .masqueSiCapture()
    }
}

/// Écran du module (registre).
let ecranParapheur = EcranDeclare(.parapheur) { EcranParapheur(modele: $0.modele) }
#endif
