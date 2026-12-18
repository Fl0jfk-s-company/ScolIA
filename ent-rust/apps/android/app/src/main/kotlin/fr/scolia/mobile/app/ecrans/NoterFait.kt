package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.core.CategorieFait
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.NoterFait
import kotlinx.coroutines.launch
import fr.scolia.mobile.core.categoriesDiscipline
import fr.scolia.mobile.core.noterFait

/**
 * « Noter un fait » d'une ligne d'appel (discipline, socle 13, lot D1) : le professeur note en quelques secondes une
 * observation positive ou à signaler sur un élève de sa portée. Le serveur décide (droit, portée, texte visible de la
 * famille) ; rien n'est gardé hors ligne, et la clé d'intention évite un double enregistrement après une coupure.
 * Les incidents, punitions et sanctions restent sur le web (D-003).
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun BoutonObservation(modele: AppModele, eleveId: String, nom: String) {
    var ouvert by remember { mutableStateOf(false) }
    var sens by remember { mutableStateOf(NoterFait.Sens.POSITIVE) }
    var texte by remember { mutableStateOf("") }
    var categorie by remember { mutableStateOf<String?>(null) }
    var visibilite by remember { mutableStateOf<Boolean?>(null) }
    var categories by remember { mutableStateOf<List<CategorieFait>>(emptyList()) }
    var tente by remember { mutableStateOf(false) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var fait by remember { mutableStateOf(false) }
    val portee = rememberCoroutineScope()

    TextButton(onClick = { ouvert = true; fait = false }, modifier = Modifier.heightIn(min = 48.dp).testTag("observation-$eleveId")) { Text("Noter un fait") }
    if (!ouvert) return

    // Catégories : liste d'établissement ; un refus ou une coupure laisse simplement la saisie sans catégorie.
    LaunchedEffect(Unit) {
        categories = try { NoterFait.categories(modele.client!!.categoriesDiscipline()) } catch (e: kotlinx.coroutines.CancellationException) { throw e } catch (e: Exception) { emptyList() }
    }
    fun fermer() { ouvert = false; texte = ""; categorie = null; visibilite = null; sens = NoterFait.Sens.POSITIVE; tente = false; erreur = null; fait = false }
    val erreurTexte = NoterFait.erreurTexte(texte)

    AlertDialog(
        properties = DIALOGUE_SECURISE,
        onDismissRequest = { if (!envoi) fermer() },
        title = { Text(if (fait) "Fait noté" else "Noter un fait : $nom") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (fait) {
                    Text("Le fait est enregistré pour $nom.")
                } else {
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        NoterFait.Sens.entries.forEach { s ->
                            FilterChip(selected = sens == s, onClick = { sens = s }, label = { Text(s.libelle) }, modifier = Modifier.heightIn(min = 48.dp))
                        }
                    }
                    if (categories.isNotEmpty()) {
                        Text("Catégorie (facultatif)", style = MaterialTheme.typography.labelMedium)
                        categories.forEach { c ->
                            FilterChip(selected = categorie == c.id, onClick = { categorie = if (categorie == c.id) null else c.id }, label = { Text(c.libelle) }, modifier = Modifier.heightIn(min = 48.dp))
                        }
                    }
                    OutlinedTextField(
                        texte, { texte = it },
                        label = { Text("Ce que tu as constaté") },
                        supportingText = { Text(if (tente) erreurTexte ?: "" else "${texte.trim().length}/${NoterFait.TEXTE_MAX}") },
                        isError = tente && erreurTexte != null,
                        modifier = Modifier.fillMaxWidth().testTag("observation-texte"),
                    )
                    Text("Visible de la famille ?", style = MaterialTheme.typography.labelMedium)
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        FilterChip(selected = visibilite == null, onClick = { visibilite = null }, label = { Text("Réglage") }, modifier = Modifier.heightIn(min = 48.dp))
                        FilterChip(selected = visibilite == true, onClick = { visibilite = true }, label = { Text("Oui") }, modifier = Modifier.heightIn(min = 48.dp))
                        FilterChip(selected = visibilite == false, onClick = { visibilite = false }, label = { Text("Non") }, modifier = Modifier.heightIn(min = 48.dp))
                    }
                    Text(NoterFait.confirmation(sens, visibilite, nom), style = MaterialTheme.typography.bodySmall)
                    erreur?.let { Text(it, color = MaterialTheme.colorScheme.error) }
                }
            }
        },
        confirmButton = {
            if (fait) {
                TextButton(onClick = { fermer() }) { Text("Fermer") }
            } else {
                TextButton(
                    enabled = !envoi,
                    onClick = {
                        tente = true
                        val corps = NoterFait.corps(eleveId, sens, categorie, texte, visibilite) ?: return@TextButton
                        envoi = true
                        erreur = null
                        portee.launch {
                            try {
                                modele.cles.executer(NoterFait.intention(corps)) { k -> modele.client!!.noterFait(corps, k) }
                                fait = true
                            } catch (e: ErreurApi.NonAuthentifie) {
                                modele.sessionPerdue()
                            } catch (e: ErreurApi.AppliTropAncienne) {
                                MiseAJour.exiger(e.message)
                            } catch (e: kotlinx.coroutines.CancellationException) {
                                throw e
                            } catch (e: ErreurApi.HorsLigne) {
                                erreur = NoterFait.MESSAGE_COUPURE
                            } catch (e: Exception) {
                                erreur = e.message ?: "Le fait n'a pas pu être noté."
                            } finally {
                                envoi = false
                            }
                        }
                    },
                ) { Text("Noter") }
            }
        },
        dismissButton = { if (!fait) TextButton(enabled = !envoi, onClick = { fermer() }) { Text("Annuler") } },
    )
}
