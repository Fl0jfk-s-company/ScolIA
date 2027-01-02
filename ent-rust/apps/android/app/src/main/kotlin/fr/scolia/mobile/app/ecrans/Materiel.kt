package fr.scolia.mobile.app.ecrans

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.journeyapps.barcodescanner.ScanContract
import com.journeyapps.barcodescanner.ScanOptions
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.inventairesMateriel
import fr.scolia.mobile.core.pointerMateriel
import fr.scolia.mobile.core.traiterDemandeMateriel
import fr.scolia.mobile.core.traitementsMateriel
import fr.scolia.mobile.core.corps
import fr.scolia.mobile.app.ui.dateFr
import fr.scolia.mobile.core.BienScanne
import fr.scolia.mobile.core.DemandeMateriel
import fr.scolia.mobile.core.rouvrirDemandeMateriel
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.Materiel
import fr.scolia.mobile.core.SignalementMaterielBody
import fr.scolia.mobile.core.bienParEtiquette
import fr.scolia.mobile.core.mesDemandesMateriel
import fr.scolia.mobile.core.signalerMateriel
import kotlinx.coroutines.launch

/**
 * Matériel (socle 44, lot M6) : scanner l'étiquette d'un objet (code `MAT:<étiquette>`), signaler une panne en deux
 * gestes et suivre ses demandes. Prêts, inventaire et file de suivi restent sur le web (D-003). Envoi après confirmation.
 */
@Composable
fun EcranMateriel(modele: AppModele) {
    val client = modele.client!!
    var saisie by rememberSaveable { mutableStateOf("") }
    var bien by remember { mutableStateOf<BienScanne?>(null) }
    var autreLieu by rememberSaveable { mutableStateOf(false) }
    var lieu by rememberSaveable { mutableStateOf("") }
    var salle by rememberSaveable { mutableStateOf<String?>(null) }
    var nature by rememberSaveable { mutableStateOf("panne") }
    var urgence by rememberSaveable { mutableStateOf("normale") }
    var description by rememberSaveable { mutableStateOf("") }
    var tente by remember { mutableStateOf(false) }
    var confirmer by remember { mutableStateOf(false) }
    var envoi by remember { mutableStateOf(false) }
    var recherche by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var recue by remember { mutableStateOf<DemandeMateriel?>(null) }
    var version by remember { mutableIntStateOf(0) }
    val portee = rememberCoroutineScope()

    fun chercher(etiquette: String) {
        recherche = true
        erreur = null
        portee.launch {
            try {
                bien = client.bienParEtiquette(etiquette)
                autreLieu = false
                recue = null
            } catch (e: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(e.message)
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: ErreurApi.Introuvable) {
                erreur = "Aucun objet n'a cette étiquette dans cet établissement."
            } catch (e: Exception) {
                erreur = e.message
            } finally {
                recherche = false
            }
        }
    }

    fun lire(code: String) {
        val s = Materiel.salleDuCode(code)
        if (s != null) {
            salle = s
            autreLieu = true
            bien = null
            recue = null
            erreur = null
            return
        }
        val e = Materiel.etiquetteDuCode(code)
        if (e == null) erreur = "Ce code n'est ni une étiquette de matériel ni une salle ScolIA." else chercher(e)
    }

    val scanner = rememberLauncherForActivityResult(ScanContract()) { r -> r.contents?.let { lire(it) } }
    val cible = bien != null || autreLieu
    val erreurDescription = Materiel.erreurDescription(description)
    val erreurLieu = if (autreLieu && salle == null) Materiel.erreurLieu(lieu) else null

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Matériel")
        Text("Scannez le code de la salle ou l'étiquette de l'objet en panne : la demande est transmise à la personne qui s'en occupe.")
        recue?.let { r ->
            Card(Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite }.testTag("materiel-recue")) {
                Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text("Demande enregistrée", style = MaterialTheme.typography.titleMedium)
                    Text("${Materiel.libelleNature(r.nature)} · ${Materiel.libelleEtatDemande(r.etat)}")
                }
            }
        }
        if (!cible) {
            Button(
                onClick = {
                    scanner.launch(
                        ScanOptions().setDesiredBarcodeFormats(ScanOptions.QR_CODE).setPrompt("Visez l'étiquette ou le code de la salle").setBeepEnabled(false),
                    )
                },
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("materiel-scanner"),
            ) { Text("Scanner un code") }
            OutlinedTextField(
                saisie, { saisie = it },
                label = { Text("Ou saisissez l'étiquette") },
                supportingText = { Text("Exemple : INF-014") },
                singleLine = true,
                keyboardOptions = KeyboardOptions(),
                modifier = Modifier.fillMaxWidth().testTag("materiel-etiquette"),
            )
            OutlinedButton(
                onClick = {
                    val e = Materiel.etiquetteSaisie(saisie)
                    if (e == null) erreur = "Saisissez l'étiquette (60 caractères au plus)." else chercher(e)
                },
                enabled = !recherche && saisie.isNotBlank(),
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("materiel-chercher"),
            ) { Text("Chercher") }
            TextButton(onClick = { autreLieu = true; erreur = null }, modifier = Modifier.heightIn(min = 48.dp)) {
                Text("L'objet n'a pas d'étiquette : signaler un lieu")
            }
            MessageErreur(erreur)
        } else {
            bien?.let { b ->
                Card(Modifier.fillMaxWidth().testTag("materiel-fiche")) {
                    Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Text(b.libelle, style = MaterialTheme.typography.titleMedium)
                        Text("Étiquette ${b.etiquette} · ${Materiel.libelleCategorie(b.categorie)}")
                        b.lieuLibelle?.let { Text("Lieu : $it") }
                        Text("État : ${Materiel.libelleEtatBien(b.etat)}${if (b.prete) " · actuellement prêté" else ""}")
                    }
                }
            }
            salle?.let { Text("Salle $it", style = MaterialTheme.typography.titleMedium, modifier = Modifier.testTag("materiel-salle")) }
            if (autreLieu) {
                OutlinedTextField(
                    lieu, { lieu = it.take(Materiel.LIEU_MAX + 20) },
                    label = { Text(if (salle == null) "Où ? (salle, bâtiment…)" else "Précision sur le lieu (facultatif)") },
                    isError = tente && erreurLieu != null,
                    supportingText = { if (tente && erreurLieu != null) Text(erreurLieu) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth().testTag("materiel-lieu"),
                )
            }
            Choix("Nature", Materiel.NATURES, nature, Materiel::libelleNature) { nature = it }
            Choix("Urgence", Materiel.URGENCES, urgence, Materiel::libelleUrgence) { urgence = it }
            OutlinedTextField(
                description, { description = it.take(Materiel.DESCRIPTION_MAX + 20) },
                label = { Text("Que se passe-t-il ?") },
                placeholder = { Text("L'image reste noire") },
                isError = tente && erreurDescription != null,
                supportingText = { if (tente && erreurDescription != null) Text(erreurDescription) },
                minLines = 3,
                modifier = Modifier.fillMaxWidth().testTag("materiel-description"),
            )
            MessageErreur(erreur)
            Button(
                onClick = {
                    tente = true
                    if (erreurDescription == null && erreurLieu == null) confirmer = true
                },
                enabled = !envoi,
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("materiel-envoyer"),
            ) { Text("Signaler") }
            TextButton(
                onClick = { bien = null; autreLieu = false; salle = null; erreur = null; tente = false },
                modifier = Modifier.heightIn(min = 48.dp),
            ) { Text("Changer d'objet") }
        }

        if (confirmer) {
            val corps: SignalementMaterielBody = bien?.let { Materiel.corpsBien(it.id, nature, urgence, description) }
                ?: Materiel.corpsLieu(lieu, nature, urgence, description, salle)
            AlertDialog(
                properties = DIALOGUE_SECURISE,
                onDismissRequest = { if (!envoi) confirmer = false },
                title = { Text("Envoyer la demande ?") },
                text = { Text("${Materiel.libelleNature(corps.nature)} (${Materiel.libelleUrgence(corps.urgence).lowercase()}) sur ${bien?.libelle ?: corps.lieuLibelle ?: "la salle ${corps.salleCode}"} : « ${corps.description} »") },
                confirmButton = {
                    TextButton(
                        enabled = !envoi,
                        modifier = Modifier.testTag("materiel-confirmer"),
                        onClick = {
                            envoi = true
                            portee.launch {
                                erreur = null
                                try {
                                    recue = modele.cles.executer(Materiel.intention(corps)) { k -> client.signalerMateriel(corps, k) }
                                    bien = null
                                    autreLieu = false
                                    salle = null
                                    saisie = ""
                                    lieu = ""
                                    description = ""
                                    tente = false
                                    version++
                                } catch (e: ErreurApi.NonAuthentifie) {
                                    modele.sessionPerdue()
                                } catch (e: ErreurApi.AppliTropAncienne) {
                                    MiseAJour.exiger(e.message)
                                } catch (e: kotlinx.coroutines.CancellationException) {
                                    throw e
                                } catch (e: ErreurApi.HorsLigne) {
                                    erreur = Materiel.MESSAGE_COUPURE
                                } catch (e: Exception) {
                                    erreur = e.message
                                } finally {
                                    envoi = false
                                    confirmer = false
                                }
                            }
                        },
                    ) { Text("Envoyer") }
                },
                dismissButton = { TextButton(enabled = !envoi, onClick = { confirmer = false }) { Text("Annuler") } },
            )
        }

        ATraiter(modele)
        InventaireEnCours(modele)

        HorizontalDivider(Modifier.padding(vertical = 8.dp))
        Titre("Mes demandes")
        Chargeur(version, modele::sessionPerdue, { Lecture(client.mesDemandesMateriel().filter { it.mienne }, false, System.currentTimeMillis()) }) { liste, _ ->
            if (liste.isEmpty()) Text("Vous n'avez rien signalé.")
            liste.forEach { d ->
                Ligne(
                    "${Materiel.libelleNature(d.nature)} · ${d.description.take(80)}",
                    "Le ${dateFr(d.creeLe)} · ${Materiel.libelleEtatDemande(d.etat)}",
                )
                if (d.etat == "resolue") {
                    TextButton(onClick = {
                        erreur = null
                        portee.launch {
                            try {
                                client.rouvrirDemandeMateriel(d.id)
                                version++
                            } catch (e: ErreurApi.NonAuthentifie) {
                                modele.sessionPerdue()
                            } catch (e: ErreurApi.AppliTropAncienne) {
                                MiseAJour.exiger(e.message)
                            } catch (e: kotlinx.coroutines.CancellationException) {
                                throw e
                            } catch (e: Exception) {
                                erreur = e.message
                            }
                        }
                    }) { Text("Toujours en panne") }
                }
                HorizontalDivider()
            }
        }
    }
}

/** Inventaire ouvert : on pointe en scannant. Rien si aucun n'est ouvert ou si je ne gère pas le matériel. */
@Composable
private fun InventaireEnCours(modele: AppModele) {
    var version by remember { mutableIntStateOf(0) }
    var saisie by rememberSaveable { mutableStateOf("") }
    var message by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    Chargeur("materiel-inventaire-$version", modele::sessionPerdue, {
        val ouvert = try {
            modele.client!!.inventairesMateriel().filter { it.statut == "ouvert" }
        } catch (e: ErreurApi.Interdit) {
            emptyList()
        }
        Lecture(ouvert, false, System.currentTimeMillis())
    }) { ouverts, _ ->
        val inventaire = ouverts.firstOrNull() ?: return@Chargeur
        fun pointer(brut: String) {
            val etiquette = Materiel.etiquetteDuCode(brut) ?: Materiel.etiquetteSaisie(brut) ?: return
            portee.launch {
                try {
                    message = modele.client!!.pointerMateriel(inventaire.id, etiquette).message
                    saisie = ""
                    version++
                } catch (e: ErreurApi.NonAuthentifie) {
                    modele.sessionPerdue()
                } catch (e: ErreurApi.AppliTropAncienne) {
                    MiseAJour.exiger(e.message)
                } catch (e: kotlinx.coroutines.CancellationException) {
                    throw e
                } catch (e: ErreurApi.Introuvable) {
                    message = "Aucun objet n'a l'étiquette $etiquette."
                } catch (e: Exception) {
                    message = e.message
                }
            }
        }
        val lecteur = rememberLauncherForActivityResult(ScanContract()) { r -> r.contents?.let { pointer(it) } }
        Titre("Inventaire : ${inventaire.libelle}")
        Text("${inventaire.pointes} pointés sur ${inventaire.attendus}")
        message?.let { Text(it) }
        Button(
            onClick = { lecteur.launch(ScanOptions().setDesiredBarcodeFormats(ScanOptions.QR_CODE).setPrompt("Visez l'étiquette").setBeepEnabled(false)) },
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("materiel-inventaire-scanner"),
        ) { Text("Scanner et pointer") }
        OutlinedTextField(saisie, { saisie = it.take(60) }, label = { Text("Ou saisissez l'étiquette") }, singleLine = true, modifier = Modifier.fillMaxWidth())
        if (saisie.isNotBlank()) {
            OutlinedButton(onClick = { pointer(saisie) }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) { Text("Pointer") }
        }
    }
}

/** RSM-171, 172 : la liste de qui répare. Rien si aucune demande ne m'est confiée ou si je n'y ai pas accès. */
@Composable
private fun ATraiter(modele: AppModele) {
    var version by remember { mutableIntStateOf(0) }
    var erreur by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    Chargeur("materiel-a-traiter-$version", modele::sessionPerdue, {
        val liste = try {
            modele.client!!.traitementsMateriel()
        } catch (e: ErreurApi.Interdit) {
            emptyList()
        }
        Lecture(liste, false, System.currentTimeMillis())
    }) { liste, _ ->
        if (liste.isNotEmpty()) Titre("À traiter")
        erreur?.let { Text(it, color = MaterialTheme.colorScheme.error) }
        liste.forEach { t ->
            var attente by rememberSaveable(t.id) { mutableStateOf(t.attenteMotif.orEmpty()) }
            var temps by rememberSaveable(t.id) { mutableStateOf(t.tempsMinutes?.toString().orEmpty()) }
            Ligne(
                "${t.ou} · ${t.description.take(80)}",
                listOfNotNull("urgence ${t.urgence}", "en retard".takeIf { t.enRetard }, t.affecteNom?.let { "confiée à $it" }).joinToString(" · "),
            )
            OutlinedTextField(attente, { attente = it.take(200) }, label = { Text("En attente de (pièce, devis…)") }, modifier = Modifier.fillMaxWidth())
            OutlinedTextField(temps, { temps = it.filter(Char::isDigit).take(5) }, label = { Text("Temps passé en minutes") }, singleLine = true, modifier = Modifier.fillMaxWidth())
            OutlinedButton(
                onClick = {
                    erreur = null
                    portee.launch {
                        try {
                            modele.client!!.traiterDemandeMateriel(t.id, t.corps(attente, temps.toIntOrNull()))
                            version++
                        } catch (e: ErreurApi.NonAuthentifie) {
                            modele.sessionPerdue()
                        } catch (e: ErreurApi.AppliTropAncienne) {
                            MiseAJour.exiger(e.message)
                        } catch (e: kotlinx.coroutines.CancellationException) {
                            throw e
                        } catch (e: Exception) {
                            erreur = e.message
                        }
                    }
                },
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("materiel-traiter-${t.id}"),
            ) { Text("Enregistrer") }
            HorizontalDivider()
        }
    }
}

@Composable
private fun Choix(titre: String, valeurs: List<String>, courant: String, libelle: (String) -> String, choisir: (String) -> Unit) {
    Text(titre, style = MaterialTheme.typography.titleSmall)
    Column(Modifier.selectableGroup()) {
        valeurs.forEach { v ->
            Row(
                Modifier.fillMaxWidth().heightIn(min = 48.dp).selectable(selected = v == courant, role = Role.RadioButton, onClick = { choisir(v) }),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                RadioButton(selected = v == courant, onClick = null)
                Text(libelle(v), Modifier.padding(start = 8.dp))
            }
        }
    }
}
