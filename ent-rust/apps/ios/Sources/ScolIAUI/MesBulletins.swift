#if os(iOS)
import ScolIACore
import SwiftUI

/// « Mes bulletins », ouvert depuis « Mon compte » (socle 49, RH16) : la liste de mes bulletins validés, et le détail de l'un
/// d'eux au toucher (l'ouverture est journalisée par le serveur). Réservé au personnel ; quelqu'un sans dossier RH voit un
/// message neutre. Jamais mis en cache hors ligne (données de paie). Le serveur n'envoie rien d'interne.
struct EcranMesBulletins: View {
    let modele: AppModele
    @State private var bulletins: [MonBulletinResume]?
    @State private var sansDossier = false
    @State private var erreur: String?

    var body: some View {
        List {
            if let e = erreur {
                Section { MessageErreur(texte: e) }
            } else if sansDossier {
                Section { Text("Votre dossier RH n'est pas encore ouvert. Voyez le secrétariat.") }
            } else if let bulletins {
                Section("Mes bulletins") {
                    if bulletins.isEmpty { Text(PaieBulletins.aucunBulletin).font(Academie.police(.footnote)) }
                    ForEach(bulletins) { r in
                        NavigationLink {
                            EcranMonBulletin(modele: modele, id: r.id)
                        } label: {
                            Ligne(titre: PaieBulletins.titreListe(r), detail: PaieBulletins.detailListe(r))
                        }
                    }
                    Text(PaieBulletins.confidentiel).font(Academie.police(.footnote))
                }
            } else {
                ProgressView().accessibilityLabel("Chargement")
            }
        }
        .navigationTitle("Mes bulletins")
        .task { @MainActor in await charger() }
    }

    @MainActor
    private func charger() async {
        guard let client = modele.client else { return }
        do {
            bulletins = try await client.paieMesBulletins()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
            erreur = m
        } catch ErreurApi.introuvable, ErreurApi.interdit {
            sansDossier = true
        } catch {
            if Task.isCancelled || error is CancellationError { return }
            erreur = error.localizedDescription
        }
    }
}

/// Le détail d'un bulletin : lignes par nature, puis les totaux.
struct EcranMonBulletin: View {
    let modele: AppModele
    let id: String
    @State private var bulletin: MonBulletin?
    @State private var erreur: String?
    @State private var pdf: URL?
    @State private var pdfEnCours = false

    var body: some View {
        List {
            if let e = erreur {
                Section { MessageErreur(texte: e) }
            } else if let b = bulletin {
                Section {
                    Text("N° \(b.resume.numero)").font(Academie.police(.footnote))
                    if let pdf {
                        ShareLink(item: pdf) { Label("Ouvrir ou enregistrer le PDF", systemImage: "doc.richtext") }
                    } else {
                        Button {
                            Task { @MainActor in await preparerPdf(b) }
                        } label: {
                            Label(pdfEnCours ? "Préparation du PDF…" : "Télécharger le PDF", systemImage: "arrow.down.doc")
                        }
                        .disabled(pdfEnCours)
                    }
                }
                ForEach(Array(PaieBulletins.groupes(b).enumerated()), id: \.offset) { _, g in
                    Section(g.titre) {
                        ForEach(Array(g.lignes.enumerated()), id: \.offset) { _, l in
                            Ligne(titre: PaieBulletins.libelleRubrique(l.rubrique),
                                  detail: l.tauxSalPm.map { "Base \(PaieBulletins.euros(l.baseCentimes)) · \(PaieBulletins.taux($0))" },
                                  droite: PaieBulletins.euros(l.montantSalCentimes))
                        }
                    }
                }
                Section("Totaux") {
                    Ligne(titre: "Brut", droite: PaieBulletins.euros(b.resume.brutCentimes))
                    Ligne(titre: "Total des cotisations salariales", droite: PaieBulletins.euros(b.totalCotisationsSalCentimes))
                    Ligne(titre: "Net avant impôt sur le revenu", droite: PaieBulletins.euros(b.netAvantPasCentimes))
                    Ligne(titre: "Impôt à la source (\(PaieBulletins.taux(b.pasTauxPm)))", droite: PaieBulletins.euros(b.pasCentimes))
                    Ligne(titre: "Net à payer", droite: PaieBulletins.euros(b.resume.netAPayerCentimes))
                    Ligne(titre: "Net imposable", droite: PaieBulletins.euros(b.netImposableCentimes))
                }
            } else {
                ProgressView().accessibilityLabel("Chargement")
            }
        }
        .navigationTitle(bulletin.map { PaieBulletins.periode(annee: $0.resume.annee, mois: $0.resume.mois) } ?? "Bulletin")
        .task { @MainActor in
            guard bulletin == nil, let client = modele.client else { return }
            do {
                bulletin = try await client.paieMonBulletin(id)
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch {
                if Task.isCancelled || error is CancellationError { return }
                erreur = error.localizedDescription
            }
        }
    }

    /// Télécharge le PDF dans un fichier temporaire (nom du bulletin), partagé par la feuille système. Jamais conservé.
    @MainActor
    private func preparerPdf(_ b: MonBulletin) async {
        guard let client = modele.client else { return }
        pdfEnCours = true
        defer { pdfEnCours = false }
        do {
            let octets = try await client.paieMonBulletinPdf(id)
            let sur = String(b.resume.numero.map { $0.isLetter || $0.isNumber || $0 == "-" ? $0 : "_" })
            let nom = "bulletin-\(sur).pdf"
            let url = FileManager.default.temporaryDirectory.appendingPathComponent(nom)
            try octets.write(to: url, options: [.atomic, .completeFileProtection])
            pdf = url
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch {
            if Task.isCancelled || error is CancellationError { return }
            erreur = error.localizedDescription
        }
    }
}
#endif
