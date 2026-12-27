package fr.scolia.mobile.core

import kotlinx.serialization.json.Json
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class MaBourseCrousTest {
    @Test
    fun decodeLeDossierDeLEtudiant() {
        val json = """{"boursier":true,"majeur":true,"demandes":[{"id":"d1","echeance":"2026-11-10","repondue":false,"reponse_texte":null,"issue":null}],
            "informations":[],"personnes":[{"user_id":"u1","nom":"Anne Martin","designation_id":null}]}"""
        val d = Json.decodeFromString(MonDossierBourse.serializer(), json)
        assertFalse(d.vide)
        assertEquals("u1", d.personnes[0].userId)
        assertEquals("Réponse attendue", BourseCrous.libelleDemande(d.demandes[0]))
    }

    @Test
    fun unDossierSansRienEstVide() {
        assertTrue(MonDossierBourse().vide)
    }
}
