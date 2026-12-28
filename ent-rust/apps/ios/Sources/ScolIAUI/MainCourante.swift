#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

let ecranMainCourante = EcranDeclare(.mainCourante) { EcranMainCourante(modele: $0.modele) }

/// Main courante de l'accueil (socle 14, lot AC6), miroir de `MainCourante.kt` : inscrire un fait, lire ceux du jour.
struct EcranMainCourante: View {
    let modele: AppModele
    @State private var rechargement = 0
    @State private var categorie = "autre"
    @State private var texte = ""
    @State private var personnes: Set<String> = []
    @State private var destinataire = ""
    @State private var tente = false
    @State private var confirmer = false
    @State private var envoi = false
    @State private var erreur: String?
    @State private var info: String?

    var body: some View {
        Form {
            if let i = info {
                Section { Text(i).accessibilityAddTraits(.updatesFrequently) }
            }
            Chargeur(modele: modele, cle: "main-courante#\(rechargement)", charger: {
                direct(try await modele.client!.mainCourante())
            }) { jour, recharger in
                Section("Inscrire un fait") {
                    Text("Des faits, sans donnée de santé : désignez les personnes par leur rôle.").font(.footnote)
                    Picker("Catégorie", selection: $categorie) {
                        ForEach(jour.categories ?? [], id: \.self) { Text(MainCourante.libelleCategorie($0)).tag($0) }
                    }
                    TextField("Ce qui s'est passé", text: $texte, axis: .vertical).lineLimit(3...8)
                    if tente, let e = MainCourante.erreurTexte(texte) {
                        Text(e).font(.footnote).foregroundStyle(.red)
                    }
                    Picker("À suivre par", selection: $destinataire) {
                        ForEach(MainCourante.destinataires, id: \.self) { Text(MainCourante.libelleDestinataire($0)).tag($0) }
                    }
                }
                Section("Personnes concernées") {
                    ForEach(MainCourante.personnes, id: \.self) { p in
                        Toggle(MainCourante.libellePersonne(p), isOn: Binding(
                            get: { personnes.contains(p) },
                            set: { if $0 { personnes.insert(p) } else { personnes.remove(p) } }
                        ))
                    }
                }
                Section {
                    if let e = erreur { MessageErreur(texte: e) }
                    Button("Inscrire le fait") {
                        tente = true
                        info = nil
                        if MainCourante.erreurTexte(texte) == nil { confirmer = true }
                    }
                    .disabled(envoi)
                }
                Section("Aujourd'hui") {
                    if (jour.entrees ?? []).isEmpty { Text("Aucun fait inscrit aujourd'hui.") }
                    ForEach(jour.entrees ?? []) { f in
                        VStack(alignment: .leading) {
                            Ligne(
                                titre: "\(Visiteurs.heure(f.survenuLe)) · \(MainCourante.libelleCategorie(f.categorie))",
                                detail: [f.texte ?? "", MainCourante.detail(f)].filter { !$0.isEmpty }.joined(separator: "\n")
                            )
                            ForEach(Array((f.suites ?? []).enumerated()), id: \.offset) { _, s in
                                Text("Suite : \(s.texte ?? "")").font(.footnote)
                            }
                        }
                    }
                    Button("Actualiser") { recharger() }
                }
            }
        }
        .navigationTitle("Main courante")
        .confirmationDialog("Inscrire le fait ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Inscrire") { envoyer() }
        } message: {
            Text("Une ligne inscrite ne s'efface pas.")
        }
    }

    private func envoyer() {
        let corps = MainCourante.corps(categorie, texte, personnes, destinataire)
        envoi = true
        erreur = nil
        Task { @MainActor in
            defer { envoi = false }
            do {
                _ = try await modele.cles.executer(MainCourante.intention(corps)) { k in try await modele.client!.noterMainCourante(corps, cle: k) }
                info = "Fait inscrit."
                texte = ""
                personnes = []
                destinataire = ""
                tente = false
                rechargement += 1
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch ErreurApi.horsLigne {
                erreur = "La connexion a échoué : le fait n'est peut-être pas inscrit. Renvoyez-le sans le modifier (il ne sera pas inscrit deux fois)."
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}
#endif
