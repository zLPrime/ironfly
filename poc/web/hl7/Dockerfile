# The HL7 validator as a service, with the version of `tests/run-validator.cs`: `POST /validateResource` returns an OperationOutcome.
# It has all FHIR packages that it loads, so it needs no network.
FROM eclipse-temurin:21-jre-alpine AS packages
WORKDIR /packages
ADD --checksum=sha256:b090bf929e1f665cf2c91583720849695bc38d2892a7c5037c56cb00817fb091 https://packages2.fhir.org/packages/hl7.fhir.r4.core/4.0.1 "hl7.fhir.r4.core#4.0.1.tgz"
ADD --checksum=sha256:f3bb9fa2083402e88a02b41f433655274e8a1cca563211c8f7ba6fd0badf537a https://packages2.fhir.org/packages/hl7.fhir.xver-extensions/0.1.0 "hl7.fhir.xver-extensions#0.1.0.tgz"
ADD --checksum=sha256:79404c9cc95491fc0155627cd039c401a6eb4748175328131e91b709a41300e2 https://packages2.fhir.org/packages/hl7.terminology.r4/6.2.0 "hl7.terminology.r4#6.2.0.tgz"
ADD --checksum=sha256:b406e75575f05676559d0759770c5939d023ee72fb2ef38e0b3259328487720a https://packages2.fhir.org/packages/hl7.fhir.uv.extensions.r4/5.2.0 "hl7.fhir.uv.extensions.r4#5.2.0.tgz"
ADD --checksum=sha256:c54ebe534cd3f2474459eaed68e54c34f09b003766605b19e5552db376f2cc42 https://packages2.fhir.org/packages/hl7.terminology/7.5.0 "hl7.terminology#7.5.0.tgz"
ADD --checksum=sha256:cabae9ff7828c05173369bd2244ab6eabafe19d65b02c140a76638c1f3a56bf9 https://packages2.fhir.org/packages/hl7.terminology.r5/7.5.0 "hl7.terminology.r5#7.5.0.tgz"
ADD --checksum=sha256:ba96da396bf1e94738105817c665647b1b3fed42090a298359eb7e5b80ff5616 https://packages2.fhir.org/packages/hl7.fhir.uv.extensions/5.4.1 "hl7.fhir.uv.extensions#5.4.1.tgz"
RUN for package in *.tgz; do mkdir "${package%.tgz}" && tar -xzf "$package" -C "${package%.tgz}" && rm "$package"; done

FROM eclipse-temurin:21-jre-alpine
RUN adduser -D hl7
USER hl7
WORKDIR /home/hl7
COPY --from=packages --chown=hl7 /packages .fhir/packages
ADD --chown=hl7 --checksum=sha256:ffbde7e60e6a949a0bc6f73461732f06f47fad96e2df13bd95094c83e5143e37 https://github.com/hapifhir/org.hl7.fhir.core/releases/download/7.0.10/validator_cli.jar .
# Its first run writes an index into each package. It is done here, so that the service needs no disk to write to.
RUN --network=none echo '{"resourceType":"Patient"}' > /tmp/patient.json \
 && java -jar validator_cli.jar /tmp/patient.json -version 4.0.1 -tx n/a -txCache n/a -no-http-access && rm /tmp/patient.json
# `-allowNetworkAccess` lets other containers reach it. `-no-http-access` still keeps it from asking other servers.
# After the line that it started, nothing is logged: about invalid JSON, it would log a part of it.
# The shell ignores the usual signal, and there is nothing to finish.
STOPSIGNAL SIGKILL
ENTRYPOINT ["sh", "-c", "java -XX:MaxRAMPercentage=75 -jar validator_cli.jar server 3000 -allowNetworkAccess -version 4.0.1 -tx n/a -txCache n/a -no-http-access -disable-default-resource-fetcher 2>&1 | sed '/HTTP Service started/q'"]
