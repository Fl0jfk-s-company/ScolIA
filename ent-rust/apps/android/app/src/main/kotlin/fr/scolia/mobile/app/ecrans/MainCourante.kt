package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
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
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MainCourante
import fr.scolia.mobile.core.Visiteurs
import fr.scolia.mobile.core.mainCourante
import fr.scolia.mobile.core.noterMainCourante
import kotlinx.coroutines.launch

/** Déclaration de l'écran du module « Main courante » (une ligne dans [RegistreEcrans]). */
val ecranMainCourante = EcranDeclare(MainCourante.MODULE) { m, _, _ -> EcranMainCourante(m) }

/**
 * Main courante de l'accueil (socle 14, lot AC6) : inscrire un fait et lire ceux du jour. Des faits, sans donnée de
 * santé ; les personnes sont désignées par leur rôle. Aucune copie sur l'appareil. Écriture après confirmation.
 */
@Composable
fun EcranMainCourante(modele: AppModele) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var version by remember { mutableIntStateOf(0) }
    var categorie by remember { mutableStateOf("autre") }
    var texte by remember { mutableStateOf("") }
    var personnes by remember { mutableStateOf(emptySet<String>()) }
    var destinataire by remember { mutableStateOf("") }
    var tente by remember { mutableStateOf(false) }
    var confirmer by remember { mutableStateOf(false) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var info by remember { mutableStateOf<String?>(null) }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Main courante")
        info?.let {
            Card(Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite }.testTag("mc-info")) {
                Text(it, Modifier.padding(16.dp))
            }
        }
        Chargeur(version, modele::sessionPerdue, { Lecture(client.mainCourante(), false, System.currentTimeMillis()) }) { jour, recharger ->
            Text("Des faits, sans donnée de santé : désignez les personnes par leur rôle.")
            Text("Catégorie", style = MaterialTheme.typography.titleSmall)
            Column(Modifier.selectableGroup()) {
                jour.categories.forEach { c ->
                    ChoixUnique(MainCourante.libelleCategorie(c), c == categorie) { categorie = c }
                }
            }
            OutlinedTextField(
                texte, { texte = it.take(MainCourante.TEXTE_MAX + 20) },
                label = { Text("Ce qui s'est passé") },
                isError = tente && MainCourante.erreurTexte(texte) != null,
                supportingText = { if (tente) MainCourante.erreurTexte(texte)?.let { Text(it) } },
                minLines = 3,
                modifier = Modifier.fillMaxWidth().testTag("mc-texte"),
            )
            Text("Personnes concernées", style = MaterialTheme.typography.titleSmall)
            MainCourante.PERSONNES.forEach { p ->
                Row(
                    Modifier.fillMaxWidth().heightIn(min = 48.dp).toggleable(
                        value = p in personnes, role = Role.Checkbox,
                        onValueChange = { coche -> personnes = if (coche) personnes + p else personnes - p },
                    ),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Checkbox(checked = p in personnes, onCheckedChange = null)
                    Text(MainCourante.libellePersonne(p), Modifier.padding(start = 8.dp))
                }
            }
            Text("À suivre par", style = MaterialTheme.typography.titleSmall)
            Column(Modifier.selectableGroup()) {
                MainCourante.DESTINATAIRES.forEach { d ->
                    ChoixUnique(MainCourante.libelleDestinataire(d), d == destinataire) { destinataire = d }
                }
            }
            MessageErreur(erreur)
            Button(
                onClick = { tente = true; info = null; if (MainCourante.erreurTexte(texte) == null) confirmer = true },
                enabled = !envoi,
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("mc-enregistrer"),
            ) { Text("Inscrire le fait") }
            Titre("Aujourd'hui")
            if (jour.entrees.isEmpty()) Text("Aucun fait inscrit aujourd'hui.", Modifier.testTag("mc-vide"))
            jour.entrees.forEach { f ->
                Ligne(
                    "${Visiteurs.heure(f.survenuLe)} · ${MainCourante.libelleCategorie(f.categorie)}",
                    listOfNotNull(f.texte, MainCourante.detail(f).ifEmpty { null }).joinToString("\n"),
                )
                f.suites.forEach { s -> Text("Suite : ${s.texte.orEmpty()}", style = MaterialTheme.typography.bodyMedium) }
                HorizontalDivider()
            }
            TextButton(onClick = recharger, modifier = Modifier.heightIn(min = 48.dp)) { Text("Actualiser") }
        }
    }

    if (confirmer) {
        val corps = MainCourante.corps(categorie, texte, personnes, destinataire)
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) confirmer = false },
            title = { Text("Inscrire le fait ?") },
            text = { Text("${MainCourante.libelleCategorie(corps.categorie)} · ${corps.texte}\nUne ligne inscrite ne s'efface pas.") },
            confirmButton = {
                TextButton(
                    enabled = !envoi,
                    modifier = Modifier.testTag("mc-confirmer"),
                    onClick = {
                        envoi = true
                        portee.launch {
                            erreur = null
                            try {
                                modele.cles.executer(MainCourante.intention(corps)) { k -> client.noterMainCourante(corps, k) }
                                info = "Fait inscrit."
                                texte = ""
                                personnes = emptySet()
                                destinataire = ""
                                tente = false
                                version++
                            } catch (e: ErreurApi.NonAuthentifie) {
                                modele.sessionPerdue()
                            } catch (e: ErreurApi.AppliTropAncienne) {
                                MiseAJour.exiger(e.message)
                            } catch (e: kotlinx.coroutines.CancellationException) {
                                throw e
                            } catch (e: ErreurApi.HorsLigne) {
                                erreur = "La connexion a échoué : le fait n'est peut-être pas inscrit. Renvoyez-le sans le modifier (il ne sera pas inscrit deux fois)."
                            } catch (e: Exception) {
                                erreur = e.message
                            } finally {
                                envoi = false
                                confirmer = false
                            }
                        }
                    },
                ) { Text("Inscrire") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { confirmer = false }) { Text("Annuler") } },
        )
    }
}

@Composable
private fun ChoixUnique(libelle: String, choisi: Boolean, choisir: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 48.dp).selectable(selected = choisi, role = Role.RadioButton, onClick = choisir),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        RadioButton(selected = choisi, onClick = null)
        Text(libelle, Modifier.padding(start = 8.dp))
    }
}
