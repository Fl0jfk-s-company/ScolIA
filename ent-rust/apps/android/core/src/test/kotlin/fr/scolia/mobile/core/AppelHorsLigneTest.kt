package fr.scolia.mobile.core

import kotlinx.serialization.json.Json
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlin.test.assertNull

/** Appel hors ligne (socle 12, AS10) : journal local et bilan d'envoi. */
class AppelHorsLigneTest {
    private fun journal(): JournalAppelHorsLigne {
        var n = 0
        return JournalAppelHorsLigne({ "op-${++n}" }, { "2026-10-12T08:04:00Z" })
    }

    @Test
    fun les_gestes_sont_notes_dans_l_ordre_sans_doublon_immediat() {
        val j = journal()
        j.noter("a1", "e1", "absent", 3)
        j.noter("a1", "e1", "absent", 3)
        j.noter("a1", "e2", "retard", 1, minutes = 7)
        j.noter("a1", "e1", "present", 3)
        assertEquals(listOf("op-1", "op-2", "op-3"), j.enAttente("a1").map { it.operationId })
        assertEquals(3, j.nbEnAttente())
        assertEquals("3 gestes enregistrés sur le téléphone, non envoyés.", AppelHorsLigne.libelleEnAttente(j.nbEnAttente()))
        assertEquals("Rien en attente.", AppelHorsLigne.libelleEnAttente(0))
    }

    @Test
    fun le_lot_part_en_json_et_la_reponse_vide_le_journal() {
        val j = journal()
        assertNull(j.corps("a1"))
        j.noter("a1", "e1", "absent", 3)
        j.noter("a1", "e2", "localise", null, lieuCode = "infirmerie")
        val corps = assertNotNull(j.corps("a1", valider = true, confirmeNonPointes = true))
        val texte = Json.encodeToString(LotAppelBody.serializer(), corps)
        assertEquals(true, texte.contains("\"operation_id\":\"op-1\"") && texte.contains("\"version_base\":3") && texte.contains("\"confirme_non_pointes\":true"))
        val r = Json { ignoreUnknownKeys = true }.decodeFromString(
            ReponseLotAppel.serializer(),
            """{"resultats":[{"operation_id":"op-1","resultat":"appliquee","raison_code":null,"rejouee":false},
                {"operation_id":"op-2","resultat":"conflit","raison_code":"ligne_modifiee","rejouee":false}],"valide":true}""",
        )
        val bilan = j.appliquerReponse("a1", r)
        assertEquals(BilanLot(2, 1, 0, true), bilan)
        assertEquals("2 gestes envoyés : appel validé, 1 à trancher par la vie scolaire.", AppelHorsLigne.libelleBilan(bilan))
        assertEquals(0, j.nbEnAttente())
        assertEquals(emptyList(), j.appelsEnAttente())
    }

    @Test
    fun une_reponse_partielle_garde_le_reste_et_la_persistance_est_fidele() {
        val j = journal()
        j.noter("a1", "e1", "absent", 1)
        j.noter("a1", "e2", "absent", 1)
        j.appliquerReponse("a1", ReponseLotAppel(listOf(ResultatOperationAppel("op-1", "refusee", "trop_ancienne"))))
        assertEquals(listOf("op-2"), j.enAttente("a1").map { it.operationId })
        val copie = journal()
        copie.importer(j.exporter())
        assertEquals(j.enAttente("a1"), copie.enAttente("a1"))
        copie.toutEffacer()
        assertEquals(0, copie.nbEnAttente())
        assertEquals("1 geste envoyé : 1 refusé.", AppelHorsLigne.libelleBilan(BilanLot(1, 0, 1, false)))
    }

    @Test
    fun la_feuille_preparee_s_ouvre_sans_reseau_et_la_validation_attend_le_retour() {
        val j = journal()
        val p = AppelPrepare("c1", "2026-10-12", "08:00:00", "09:00:00", "4B", "EPS", null, listOf(ElevePrepare("e1", "Léa Martin"), ElevePrepare("e2", "Tom Petit")))
        val id = AppelHorsLigne.idLocal("c1", "2026-10-12")
        assertEquals(true, AppelHorsLigne.estLocal(id))
        assertEquals(listOf("present", "present"), AppelHorsLigne.appelLocal(p, j).lignes.map { it.etat })

        // Tous présents : la validation seule est gardée, et le lot part même sans geste.
        j.demanderValidation(id)
        assertEquals(1, j.nbEnAttente())
        assertEquals(emptyList(), assertNotNull(j.corps(id)).operations)
        assertNotNull(assertNotNull(j.corps(id)).valider)

        j.noter(id, "e2", "absent", null)
        assertEquals(listOf("present", "absent"), AppelHorsLigne.appelLocal(p, j).lignes.map { it.etat })

        // Le journal survit au redémarrage, puis passe sous l'identifiant du serveur.
        val relu = journal()
        relu.importer(j.exporter())
        relu.renommer(id, "a9")
        assertEquals(listOf("a9"), relu.appelsEnAttente())
        assertEquals(true, relu.validationDemandee("a9"))
        relu.appliquerReponse("a9", ReponseLotAppel(listOf(ResultatOperationAppel(relu.enAttente("a9").first().operationId, "appliquee")), valide = true))
        assertEquals(0, relu.nbEnAttente())
    }
}
