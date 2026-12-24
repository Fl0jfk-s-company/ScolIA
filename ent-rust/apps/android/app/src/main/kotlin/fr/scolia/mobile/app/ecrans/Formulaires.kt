package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.Checkbox
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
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
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.SnapshotStateMap
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ARepondre
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.FrmQuestion
import fr.scolia.mobile.core.FrmRecu
import fr.scolia.mobile.core.FrmSaisie
import fr.scolia.mobile.core.Formulaires
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.formulairePourRepondre
import fr.scolia.mobile.core.formulairesARepondre
import fr.scolia.mobile.core.repondreFormulaire
import fr.scolia.mobile.core.repondreFormulaireAnonyme
import kotlinx.coroutines.launch

/**
 * Formulaires publiés à remplir (socle 18) : la famille répond pour son enfant, l'élève pour lui-même ; le serveur calcule
 * le répondant et valide tout. Les grilles, classements et autorisations (accords) se terminent sur le web (D-003).
 * Aucune lecture ni réponse ne passe par le cache hors ligne : ces réponses peuvent toucher à la vie privée.
 */
@Composable
fun EcranFormulaires(modele: AppModele) {
    val client = modele.client!!
    var ouvert by remember { mutableStateOf<ARepondre?>(null) }
    var version by remember { mutableIntStateOf(0) }
    val courant = ouvert
    if (courant != null) {
        EcranRemplir(modele, courant, retour = { ouvert = null; version++ })
        return
    }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Formulaires")
        Chargeur(version, modele::sessionPerdue, {
            // Prénoms des enfants : meilleur effort (un élève n'a pas de famille, et un échec ne bloque pas la liste).
            val prenoms = try { client.mesEnfants().associate { it.id to it.prenom } } catch (e: ErreurApi.NonAuthentifie) { throw e } catch (e: kotlinx.coroutines.CancellationException) { throw e } catch (e: Exception) { emptyMap() }
            Lecture(client.formulairesARepondre() to prenoms, false, System.currentTimeMillis())
        }) { (liste, prenoms), _ ->
            if (liste.isEmpty()) Text("Aucun formulaire à remplir.")
            liste.forEach { a ->
                Card(Modifier.fillMaxWidth().heightIn(min = 72.dp).clickable(role = Role.Button) { ouvert = a }.testTag("formulaire-${a.formulaireId}")) {
                    Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text(a.titre, style = MaterialTheme.typography.titleMedium)
                        prenoms[a.eleveId]?.let { Text("Pour $it") }
                        Formulaires.libelleEcheance(a.echeance)?.let { Text(it) }
                        Text(Formulaires.libelleEtat(a), color = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                }
            }
        }
    }
}

@Composable
private fun EcranRemplir(modele: AppModele, a: ARepondre, retour: () -> Unit) {
    val client = modele.client!!
    val saisies: SnapshotStateMap<String, FrmSaisie> = remember { mutableStateMapOf() }
    var tente by remember { mutableStateOf(false) }
    var confirmer by remember { mutableStateOf(false) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var recu by remember { mutableStateOf<FrmRecu?>(null) }
    val portee = rememberCoroutineScope()

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        TextButton(onClick = retour, modifier = Modifier.heightIn(min = 48.dp)) { Text("‹ Formulaires") }
        Titre(a.titre)
        if (a.anonyme) {
            Text(Formulaires.NOTICE_ANONYME, Modifier.testTag("formulaire-anonyme"), color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        val r = recu
        if (r != null) {
            Card(Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite }.testTag("formulaire-recu")) {
                Text(Formulaires.libelleRecu(r), Modifier.padding(16.dp), style = MaterialTheme.typography.titleMedium)
            }
            Button(onClick = retour, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) { Text("Retour aux formulaires") }
            return@Column
        }
        Chargeur(a.formulaireId + a.eleveId, modele::sessionPerdue, {
            Lecture(client.formulairePourRepondre(a.formulaireId, a.eleveId), false, System.currentTimeMillis())
        }) { st, _ ->
            val etat = saisies.toMap()
            val erreurs = Formulaires.erreurs(st, etat)
            val web = Formulaires.aTerminerSurLeWeb(st, etat, a.dejaRepondu)
            st.sections.forEach { sec ->
                val visibles = Formulaires.visibles(st, etat)
                val questions = sec.questions.filter { it.id in visibles }
                if (questions.isEmpty()) return@forEach
                Text(sec.titre, style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(top = 8.dp))
                sec.aide?.let { Text(it, color = MaterialTheme.colorScheme.onSurfaceVariant) }
                questions.forEach { q ->
                    Question(q, etat[q.id], erreurs[q.id].takeIf { tente }) { saisies[q.id] = it }
                    HorizontalDivider()
                }
            }
            if (web.isNotEmpty()) {
                Text(
                    "À terminer sur le web : " + web.joinToString(" ; ") { it.libelle } + ". Ouvrez ScolIA sur un ordinateur pour envoyer ce formulaire.",
                    Modifier.testTag("formulaire-web"),
                    color = MaterialTheme.colorScheme.error,
                )
            }
            MessageErreur(erreur)
            Button(
                onClick = {
                    tente = true
                    if (erreurs.isEmpty() && web.isEmpty()) confirmer = true
                },
                enabled = !envoi && web.isEmpty() && !(a.anonyme && a.dejaRepondu),
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("formulaire-envoyer"),
            ) { Text(if (a.anonyme) "Envoyer ma participation" else if (a.dejaRepondu) "Remplacer ma réponse" else "Envoyer") }

            if (confirmer) {
                val corps = Formulaires.corps(a.eleveId, st, etat)
                AlertDialog(
                    properties = DIALOGUE_SECURISE,
                    onDismissRequest = { if (!envoi) confirmer = false },
                    title = { Text(if (a.dejaRepondu) "Remplacer votre réponse ?" else "Envoyer votre réponse ?") },
                    text = { Text("« ${a.titre} » sera transmis à l'établissement." ) },
                    confirmButton = {
                        TextButton(
                            enabled = !envoi,
                            modifier = Modifier.testTag("formulaire-confirmer"),
                            onClick = {
                                envoi = true
                                portee.launch {
                                    erreur = null
                                    try {
                                        recu = if (a.anonyme) {
                                            client.repondreFormulaireAnonyme(a.formulaireId, Formulaires.corpsAnonyme(corps))
                                        } else {
                                            modele.cles.executer(Formulaires.intention(a.formulaireId, corps)) { k ->
                                                client.repondreFormulaire(a.formulaireId, corps, k)
                                            }
                                        }
                                    } catch (e: ErreurApi.NonAuthentifie) {
                                        modele.sessionPerdue()
                                    } catch (e: ErreurApi.AppliTropAncienne) {
                                        MiseAJour.exiger(e.message)
                                    } catch (e: kotlinx.coroutines.CancellationException) {
                                        throw e
                                    } catch (e: ErreurApi.HorsLigne) {
                                        erreur = Formulaires.MESSAGE_COUPURE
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
        }
    }
}

@Composable
private fun Question(q: FrmQuestion, v: FrmSaisie?, erreur: String?, change: (FrmSaisie) -> Unit) {
    val titre = q.libelle + if (q.obligatoire) " *" else ""
    Column(Modifier.fillMaxWidth().testTag("question-${q.id}"), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        when {
            Formulaires.informationSeule(q) -> {
                Text(q.libelle, style = MaterialTheme.typography.bodyLarge)
            }
            !Formulaires.priseEnCharge(q) -> {
                Text(titre, style = MaterialTheme.typography.bodyLarge)
                Text("À remplir sur le web.", color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            q.type == "prise_connaissance" -> Row(
                Modifier.fillMaxWidth().heightIn(min = 48.dp)
                    .toggleable(value = v?.confirme == true, role = Role.Checkbox, onValueChange = { change(FrmSaisie(confirme = it)) }),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Checkbox(checked = v?.confirme == true, onCheckedChange = null)
                Text(titre, Modifier.padding(start = 8.dp))
            }
            Formulaires.choixUnique(q) || Formulaires.choixMultiple(q) -> {
                Text(titre, style = MaterialTheme.typography.bodyLarge)
                val multiple = Formulaires.choixMultiple(q)
                q.options.forEach { o ->
                    val coche = v?.options?.contains(o.id) == true
                    Row(
                        Modifier.fillMaxWidth().heightIn(min = 48.dp).let {
                            if (multiple) it.toggleable(value = coche, role = Role.Checkbox, onValueChange = { on ->
                                change(FrmSaisie(options = (v?.options.orEmpty()).let { s -> if (on) s + o.id else s - o.id }))
                            }) else it.selectable(selected = coche, role = Role.RadioButton, onClick = { change(FrmSaisie(options = setOf(o.id))) })
                        },
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        if (multiple) Checkbox(checked = coche, onCheckedChange = null) else RadioButton(selected = coche, onClick = null)
                        Text(o.libelle, Modifier.padding(start = 8.dp))
                    }
                }
            }
            else -> OutlinedTextField(
                v?.texte.orEmpty(), { change(FrmSaisie(texte = it)) },
                label = { Text(titre) },
                placeholder = {
                    Text(
                        when (q.type) {
                            "date" -> "jj/mm/aaaa"
                            "heure" -> "8:30"
                            else -> ""
                        },
                    )
                },
                minLines = if (Formulaires.texteLong(q)) 3 else 1,
                isError = erreur != null,
                modifier = Modifier.fillMaxWidth().testTag("saisie-${q.id}"),
            )
        }
        q.aide?.let { Text(it, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant) }
        if (erreur != null) Text(erreur, color = MaterialTheme.colorScheme.error)
    }
}
